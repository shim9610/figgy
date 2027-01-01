//! Pure text rendering onto the CPU raster `Canvas`.
//!
//! No window or event-loop dependency — the caller passes in a canvas and we
//! draw into it. With the default `font-sans` feature, Liberation Sans (SIL
//! OFL 1.1) is bundled in four styles, so text draws even on systems without
//! the requested font: if `RichText.font` is empty or unresolvable, the
//! bundled font is used. Without it, the first registered family, then a
//! system face on native, takes its place, and text no face can draw fails
//! with [`FiggyError::NoFont`](crate::FiggyError::NoFont) (#525). A
//! character the resolved face cannot draw falls back per character to a face
//! that can (registered faces, the bundled face, then system faces on native),
//! so it does not render as a `.notdef` box.
//!
//! Layering: the segment layout policy (the script layout of
//! `script_placement`, underline bars, character-set mapping, the measure
//! envelope) lives here and is backend-independent. The glyph layer below it — metrics and
//! alpha-mask rasterization — is fontdb (font lookup) + swash (scaling), all
//! pure Rust, so the whole stack compiles for wasm32-unknown-unknown.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use arc_swap::ArcSwap;

#[cfg(test)]
pub(crate) static FONT_REGISTRATION_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

use swash::FontRef;
use swash::scale::{Render, ScaleContext, Source};

use crate::color::Color;
use crate::layout::RectF;
use crate::raster::Canvas;
use crate::text::{RichSegment, RichText};

mod math_font;
mod math_layout;

/// Per-character fallback decisions depend only on the character and the
/// requested style: the chain after the primary face is the same whichever
/// family missed.
type FallbackKey = (char, bool, bool);
/// One fontdb face parsed once over stable (leaked) backing bytes. Keeping the
/// parsed `FontRef` keeps one swash `CacheKey` per face, so every character
/// and thread that resolves to the face shares its scaler and glyph caches.
type FaceBacking = FontRef<'static>;

struct ResolvedFontCache {
    generation: u64,
    /// Resolved face per family name, one slot per (bold, italic) style;
    /// the inner `None` records that no face resolves.
    fonts: HashMap<String, [Option<Option<FontRef<'static>>>; 4]>,
    /// Face drawing each character its primary face cannot draw; `None`
    /// records that no face can, so the chain is not walked again.
    fallbacks: HashMap<FallbackKey, Option<FontRef<'static>>>,
}

impl ResolvedFontCache {
    fn new() -> Self {
        Self {
            generation: 0,
            fonts: HashMap::new(),
            fallbacks: HashMap::new(),
        }
    }

    /// Forget every decision made under an older font generation: a newly
    /// registered face may now win a family lookup or draw a character.
    fn revalidate(&mut self) {
        let generation = font_generation();
        if self.generation != generation {
            self.generation = generation;
            self.fonts.clear();
            self.fallbacks.clear();
        }
    }
}

// Bundled fonts, each behind its own Cargo feature (#525); `bundled-fonts`,
// on by default, enables them all:
//   - `font-sans`: Liberation Sans, the default face, four styles (SIL OFL
//     1.1, fonts/LICENSE-LiberationSans.txt).
//   - `font-handwritten`: Dewdrop Pen v0.105, the handwritten face the sketch
//     draw style selects, four styles (MIT, fonts/LICENSE-DewdropPen.txt).
//   - `font-math`: New Computer Modern Math, in `math_font`.
// One more is optional and off by default, outside `bundled-fonts`:
//   - `font-dashboard`: Figgy Dashboard Sans v0.102, four weights (MIT,
//     fonts/LICENSE-FiggyDashboardSans.txt), which `RichText.font` names
//     by family ([`dashboard_font`]); the dashboard theme family uses it
//     (#527).

#[cfg(feature = "font-sans")]
static EMBEDDED_REGULAR: &[u8] = include_bytes!("../fonts/LiberationSans-Regular.ttf");
#[cfg(feature = "font-sans")]
static EMBEDDED_BOLD: &[u8] = include_bytes!("../fonts/LiberationSans-Bold.ttf");
#[cfg(feature = "font-sans")]
static EMBEDDED_ITALIC: &[u8] = include_bytes!("../fonts/LiberationSans-Italic.ttf");
#[cfg(feature = "font-sans")]
static EMBEDDED_BOLD_ITALIC: &[u8] = include_bytes!("../fonts/LiberationSans-BoldItalic.ttf");
#[cfg(feature = "font-handwritten")]
static HANDWRITTEN_REGULAR: &[u8] = include_bytes!("../fonts/DewdropPen-Regular.otf");
#[cfg(feature = "font-handwritten")]
static HANDWRITTEN_BOLD: &[u8] = include_bytes!("../fonts/DewdropPen-Bold.otf");
#[cfg(feature = "font-handwritten")]
static HANDWRITTEN_ITALIC: &[u8] = include_bytes!("../fonts/DewdropPen-Italic.otf");
#[cfg(feature = "font-handwritten")]
static HANDWRITTEN_BOLD_ITALIC: &[u8] = include_bytes!("../fonts/DewdropPen-BoldItalic.otf");

#[cfg(feature = "font-dashboard")]
static DASHBOARD_REGULAR: &[u8] = include_bytes!("../fonts/FiggyDashboardSans-Regular.otf");
#[cfg(feature = "font-dashboard")]
static DASHBOARD_MEDIUM: &[u8] = include_bytes!("../fonts/FiggyDashboardSans-Medium.otf");
#[cfg(feature = "font-dashboard")]
static DASHBOARD_SEMIBOLD: &[u8] = include_bytes!("../fonts/FiggyDashboardSans-SemiBold.otf");
#[cfg(feature = "font-dashboard")]
static DASHBOARD_BOLD: &[u8] = include_bytes!("../fonts/FiggyDashboardSans-Bold.otf");

#[cfg(feature = "font-sans")]
fn embedded_bytes(bold: bool, italic: bool) -> &'static [u8] {
    match (bold, italic) {
        (false, false) => EMBEDDED_REGULAR,
        (true, false) => EMBEDDED_BOLD,
        (false, true) => EMBEDDED_ITALIC,
        (true, true) => EMBEDDED_BOLD_ITALIC,
    }
}

#[cfg(feature = "font-handwritten")]
fn handwritten_bytes(bold: bool, italic: bool) -> &'static [u8] {
    match (bold, italic) {
        (false, false) => HANDWRITTEN_REGULAR,
        (true, false) => HANDWRITTEN_BOLD,
        (false, true) => HANDWRITTEN_ITALIC,
        (true, true) => HANDWRITTEN_BOLD_ITALIC,
    }
}

/// The scanned system fonts (native targets only — on wasm there is no system
/// to scan; hosts register fonts at runtime via [`register_font_bytes`]).
///
/// The database never changes after its scan. A face's bytes are copied once
/// per font file, on the first face of that file that resolves, so the faces
/// of one collection (`.ttc`) share one copy; each face is parsed once, so it
/// keeps one swash `CacheKey`. Both happen in `OnceLock` slots, without a lock
/// shared across faces.
#[cfg(not(target_arch = "wasm32"))]
struct SystemFonts {
    db: fontdb::Database,
    /// Face id to (face slot, file slot).
    slots: HashMap<fontdb::ID, (usize, usize)>,
    faces: Vec<OnceLock<Option<FaceBacking>>>,
    files: Vec<OnceLock<Option<&'static [u8]>>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl SystemFonts {
    fn scan() -> Self {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let mut file_slot: HashMap<std::path::PathBuf, usize> = HashMap::new();
        let mut slots = HashMap::new();
        let (mut face_count, mut file_count) = (0, 0);
        for face in db.faces() {
            let mut next_file = || {
                file_count += 1;
                file_count - 1
            };
            let file = match &face.source {
                fontdb::Source::File(path) | fontdb::Source::SharedFile(path, _) => {
                    *file_slot.entry(path.clone()).or_insert_with(next_file)
                }
                // A scan reads files only; any other source is its own file.
                fontdb::Source::Binary(_) => next_file(),
            };
            slots.insert(face.id, (face_count, file));
            face_count += 1;
        }
        Self {
            db,
            slots,
            faces: (0..face_count).map(|_| OnceLock::new()).collect(),
            files: (0..file_count).map(|_| OnceLock::new()).collect(),
        }
    }

    /// The parsed face for `id`, copying its file's bytes on first use.
    fn backing(&self, id: fontdb::ID) -> Option<FaceBacking> {
        let &(face, file) = self.slots.get(&id)?;
        *self.faces.get(face)?.get_or_init(|| {
            let index = self.db.face(id)?.index;
            let bytes = (*self.files.get(file)?.get_or_init(|| {
                self.db.with_face_data(id, |data, index| {
                    // Parse before copying, so a file swash cannot read is
                    // never leaked.
                    FontRef::from_index(data, index as usize)?;
                    Some(&*Box::leak(data.to_vec().into_boxed_slice()))
                })?
            }))?;
            FontRef::from_index(bytes, index as usize)
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn system_fonts() -> &'static SystemFonts {
    static FONTS: OnceLock<SystemFonts> = OnceLock::new();
    FONTS.get_or_init(SystemFonts::scan)
}

#[cfg(not(target_arch = "wasm32"))]
fn font_db() -> &'static fontdb::Database {
    &system_fonts().db
}

/// Runtime-registered fonts — works on every target (fontdb itself compiles
/// on wasm; only the system *scan* is native-only). Registered families win
/// over system fonts so native and wasm resolve identically once a host has
/// registered its fonts.
///
/// One immutable snapshot. Lookups read the current one through
/// [`FontRegistry::fonts`] without a lock; a registration builds a successor
/// and publishes it, and a reader still holding the older snapshot keeps it
/// until it lets go.
#[derive(Clone, Default)]
struct RegisteredFonts {
    db: fontdb::Database,
    /// Each registered face parsed once over its file's bytes, which are
    /// leaked once at registration: every lookup of the face returns the same
    /// `FontRef`, so it keeps one swash `CacheKey`.
    faces: HashMap<fontdb::ID, FaceBacking>,
    /// The first family name of every face, first registered first: the
    /// per-character fallback order.
    fallback_families: Vec<String>,
}

impl RegisteredFonts {
    fn lookup(&self, family: &str, bold: bool, italic: bool) -> Option<FaceBacking> {
        let id = query_font(&self.db, family, bold, italic)?;
        self.faces.get(&id).copied()
    }

    /// Registered face that draws `ch`: registered families in registration
    /// order, each through the same style matching as a family lookup.
    fn fallback(&self, ch: char, bold: bool, italic: bool) -> Option<FaceBacking> {
        let families = self.fallback_families.iter().map(String::as_str);
        let id = first_face_drawing(&self.db, families, ch, bold, italic)?;
        self.faces.get(&id).copied()
    }

    /// This snapshot with `bytes` added, and the families the file declares.
    /// Owned bytes are leaked only when the file has a usable face; static
    /// bytes are read where they are, never copied (#833).
    fn with_font(
        &self,
        bytes: FontBytes,
    ) -> Result<(Self, Vec<String>, &'static [u8]), crate::FiggyError> {
        let leaked: &'static [u8] = match bytes {
            FontBytes::Static(bytes) => {
                if !has_usable_face(Arc::new(bytes)) {
                    return Err(no_usable_face());
                }
                bytes
            }
            FontBytes::Owned(bytes) => {
                // Probe on a scratch database first, so a file without a
                // usable face is dropped rather than leaked.
                let bytes = Arc::new(bytes);
                if !has_usable_face(bytes.clone()) {
                    return Err(no_usable_face());
                }
                let bytes = Arc::try_unwrap(bytes).map_err(|_| {
                    crate::FiggyError::internal("font bytes are not shared after probing")
                })?;
                Box::leak(bytes.into_boxed_slice())
            }
        };

        let mut next = self.clone();
        let source: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(leaked);
        let ids = next.db.load_font_source(fontdb::Source::Binary(source));
        let mut families: Vec<String> = Vec::new();
        for id in ids {
            let Some(face) = next.db.face(id) else {
                continue;
            };
            let Some((name, _)) = face.families.first() else {
                continue;
            };
            if !families.contains(name) {
                families.push(name.clone());
            }
            if !next.fallback_families.contains(name) {
                next.fallback_families.push(name.clone());
            }
            if let Some(parsed) = FontRef::from_index(leaked, face.index as usize) {
                next.faces.insert(id, parsed);
            }
        }
        Ok((next, families, leaked))
    }
}

/// The bytes of a font file to register: a vector the registry keeps (and
/// leaks once), or a slice that already lives for the whole program, read in
/// place (#833).
enum FontBytes {
    Owned(Vec<u8>),
    Static(&'static [u8]),
}

impl FontBytes {
    fn as_slice(&self) -> &[u8] {
        match self {
            FontBytes::Owned(bytes) => bytes,
            FontBytes::Static(bytes) => bytes,
        }
    }
}

/// Whether `bytes` hold a face with a family name, probed on a scratch
/// database that is dropped afterwards.
fn has_usable_face(bytes: Arc<dyn AsRef<[u8]> + Send + Sync>) -> bool {
    let mut probe = fontdb::Database::new();
    let ids = probe.load_font_source(fontdb::Source::Binary(bytes));
    ids.iter()
        .filter_map(|id| probe.face(*id))
        .any(|face| !face.families.is_empty())
}

fn no_usable_face() -> crate::FiggyError {
    crate::FiggyError::InvalidFont {
        reason: "the data contains no usable face",
    }
}

/// The registered fonts and their registration state.
struct FontRegistry {
    /// The current snapshot; read without a lock.
    fonts: ArcSwap<RegisteredFonts>,
    /// Exact font bytes to the families their first registration reported.
    /// Held only while registering, which also serializes registrations.
    ///
    /// This lock is the one approved exception to rule 4 (no lock-based
    /// synchronization; maintainer decision in #160, 2026-11-15). It is held
    /// only inside [`register_font_bytes`] and [`register_font_static`]; lookups read the `fonts`
    /// `ArcSwap` snapshot and never take it. `ci/verify.py static` refuses
    /// every other `Mutex` and `RwLock` in product code.
    #[allow(
        clippy::disallowed_types,
        reason = "the approved font registration lock (#160)"
    )]
    registered: std::sync::Mutex<HashMap<&'static [u8], Vec<String>>>,
}

impl FontRegistry {
    fn new() -> Self {
        Self {
            fonts: ArcSwap::from_pointee(RegisteredFonts::default()),
            #[allow(
                clippy::disallowed_types,
                reason = "the approved font registration lock (#160)"
            )]
            registered: std::sync::Mutex::new(HashMap::new()),
        }
    }

    /// Register `bytes` and return its families, plus the generation to
    /// publish when the bytes were new (`None` for a repeat).
    fn register(
        &self,
        bytes: FontBytes,
        generation: u64,
    ) -> Result<(Vec<String>, Option<u64>), crate::FiggyError> {
        let mut registered = self
            .registered
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(families) = registered.get(bytes.as_slice()) {
            return Ok((families.clone(), None));
        }
        let successor = generation
            .checked_add(1)
            .ok_or(crate::FiggyError::CounterExhausted {
                counter: "font generation",
            })?;
        let (next, families, leaked) = self.fonts.load().with_font(bytes)?;
        self.fonts.store(Arc::new(next));
        registered.insert(leaked, families.clone());
        Ok((families, Some(successor)))
    }
}

fn font_registry() -> &'static FontRegistry {
    static REGISTRY: OnceLock<FontRegistry> = OnceLock::new();
    REGISTRY.get_or_init(FontRegistry::new)
}

/// Register a font (TTF/OTF/TTC bytes) for `RichText.font` family lookup.
/// Returns the family names the file declares, or
/// [`FiggyError::InvalidFont`](crate::FiggyError::InvalidFont) when the bytes
/// parse to no usable face. Registering the exact same bytes again is
/// idempotent; different font files declaring the same family still coexist.
/// A registered face also supplies characters the configured family cannot
/// draw (per-character fallback), so registering a font can change text
/// whose `font` names another family.
pub fn register_font_bytes(bytes: Vec<u8>) -> crate::Result<Vec<String>> {
    register_font(FontBytes::Owned(bytes))
}

/// [`register_font_bytes`] for bytes that live for the whole program, such
/// as a font built into the binary with `include_bytes!` or one the host
/// keeps for its own interface: the registry reads the slice where it is,
/// with no copy (#833). The same rules, errors and idempotence as
/// [`register_font_bytes`]; the same bytes registered through either call
/// are one registration.
pub fn register_font_static(bytes: &'static [u8]) -> crate::Result<Vec<String>> {
    register_font(FontBytes::Static(bytes))
}

fn register_font(bytes: FontBytes) -> crate::Result<Vec<String>> {
    let generation = font_generation();
    let (families, successor) = font_registry().register(bytes, generation)?;
    let Some(successor) = successor else {
        return Ok(families);
    };
    // A family that previously missed (and was cached as the bundled
    // fallback) may now resolve, and a character no face could draw may now
    // have one — invalidate every thread's resolution and fallback caches
    // via the generation counter. Glyph caches key on each font's own
    // CacheKey, so they stay valid.
    FONT_GENERATION.store(successor, std::sync::atomic::Ordering::Release);
    Ok(families)
}

/// Family name of the bundled default face. With `font-sans` on, naming it
/// always resolves to a Liberation Sans face (registered, installed, or the
/// bundled copy, in normal resolution order), so it is always available;
/// which copy is drawn is not guaranteed to be the bundled one.
const BUNDLED_FAMILY: &str = "Liberation Sans";

/// Whether `family` names a face the text stack can actually draw with,
/// rather than one it silently replaces with the default face.
///
/// `RichText.font` falls back when its family is neither registered
/// ([`register_font_bytes`]) nor installed (native system font database):
/// to the bundled Liberation Sans with the `font-sans` feature, otherwise to
/// the first registered family, then a system face on native. Hosts that
/// want to report a typo or a missing font check the name here first.
/// Matching is the one resolution uses (fontdb's exact, case-sensitive
/// family name), so `true` means resolution finds a face for the family.
/// The empty string names the default face: it is available when some face
/// resolves (always, with `font-sans`). With `font-sans`, `"Liberation Sans"`
/// is always available too, on wasm included, and with `font-dashboard` so
/// are `"Figgy Dashboard Sans"`, `"Figgy Dashboard Sans Medium"` and
/// `"Figgy Dashboard Sans SemiBold"` (#527); apart from those, on wasm only
/// registered fonts count, because there is no system font database.
/// Generic CSS names such as `"sans-serif"` are not family names and report
/// `false`, because resolution falls back for them.
///
/// Reads the registered-font snapshot and the system database without a lock.
pub fn font_family_available(family: &str) -> bool {
    if family.is_empty() {
        return default_font(false, false).is_some();
    }
    if cfg!(feature = "font-sans") && family == BUNDLED_FAMILY {
        return true;
    }
    query_font(&font_registry().fonts.load().db, family, false, false).is_some()
        || dashboard_font(family, false).is_some()
        || system_family_available(family)
}

#[cfg(not(target_arch = "wasm32"))]
fn system_family_available(family: &str) -> bool {
    query_font(font_db(), family, false, false).is_some()
}

#[cfg(target_arch = "wasm32")]
fn system_family_available(_family: &str) -> bool {
    false
}

/// The registered face for `family`, then, with the `font-dashboard`
/// feature, the bundled Figgy Dashboard Sans face the family names
/// ([`dashboard_font`]): a host's registered files win, as they win over
/// installed ones.
fn lookup_registered_font(family: &str, bold: bool, italic: bool) -> Option<FaceBacking> {
    font_registry()
        .fonts
        .load()
        .lookup(family, bold, italic)
        .or_else(|| dashboard_font(family, bold))
}

/// The family names of the bundled Figgy Dashboard Sans (#527): Regular,
/// with Bold for a bold segment, and the Medium and SemiBold weights under
/// their legacy (RIBBI) family names. The font files name every weight's
/// typographic family "Figgy Dashboard Sans", so these names are matched
/// here rather than through a font database.
#[cfg(feature = "font-dashboard")]
const DASHBOARD_FAMILY: &str = "Figgy Dashboard Sans";
#[cfg(feature = "font-dashboard")]
const DASHBOARD_MEDIUM_FAMILY: &str = "Figgy Dashboard Sans Medium";
#[cfg(feature = "font-dashboard")]
const DASHBOARD_SEMIBOLD_FAMILY: &str = "Figgy Dashboard Sans SemiBold";

/// The bundled Figgy Dashboard Sans face `family` names (#527), parsed once
/// per weight: "Figgy Dashboard Sans" is Regular, or Bold when `bold`;
/// "Figgy Dashboard Sans Medium" and "Figgy Dashboard Sans SemiBold" are
/// those weights in either case, as a family with one face resolves. The
/// font has no italic, so an italic segment takes the upright face. `None`
/// for any other family and without the `font-dashboard` feature, so
/// resolution goes on to the system fonts and the default face.
fn dashboard_font(family: &str, bold: bool) -> Option<FontRef<'static>> {
    #[cfg(feature = "font-dashboard")]
    {
        static REGULAR: OnceLock<FontRef<'static>> = OnceLock::new();
        static MEDIUM: OnceLock<FontRef<'static>> = OnceLock::new();
        static SEMIBOLD: OnceLock<FontRef<'static>> = OnceLock::new();
        static BOLD: OnceLock<FontRef<'static>> = OnceLock::new();
        let (cell, bytes) = match (family, bold) {
            (DASHBOARD_FAMILY, false) => (&REGULAR, DASHBOARD_REGULAR),
            (DASHBOARD_FAMILY, true) => (&BOLD, DASHBOARD_BOLD),
            (DASHBOARD_MEDIUM_FAMILY, _) => (&MEDIUM, DASHBOARD_MEDIUM),
            (DASHBOARD_SEMIBOLD_FAMILY, _) => (&SEMIBOLD, DASHBOARD_SEMIBOLD),
            _ => return None,
        };
        Some(*cell.get_or_init(|| bundled_face(bytes)))
    }
    #[cfg(not(feature = "font-dashboard"))]
    {
        let _ = (family, bold);
        None
    }
}

fn lookup_registered_fallback(ch: char, bold: bool, italic: bool) -> Option<FaceBacking> {
    font_registry().fonts.load().fallback(ch, bold, italic)
}

/// Whether `face` can draw `ch`: its charmap maps `ch` to a real glyph
/// rather than `.notdef` (glyph 0), and the face has outlines. Glyphs
/// rasterize from outline sources only, so a bitmap-only face (colour emoji)
/// would map the character yet draw nothing.
fn draws(face: FontRef<'_>, ch: char) -> bool {
    const OUTLINE_TABLES: [&[u8; 4]; 3] = [b"glyf", b"CFF ", b"CFF2"];
    face.charmap().map(ch) != 0
        && OUTLINE_TABLES
            .iter()
            .any(|tag| face.table(swash::tag_from_bytes(tag)).is_some())
}

/// First of `families`, in the order given, whose face for the requested
/// style (fontdb's CSS matching, as in a family lookup) draws `ch`. Probing
/// only borrows each candidate's data (registered bytes or a temporary file
/// mapping), so nothing is copied or leaked here.
fn first_face_drawing<'a>(
    db: &fontdb::Database,
    families: impl IntoIterator<Item = &'a str>,
    ch: char,
    bold: bool,
    italic: bool,
) -> Option<fontdb::ID> {
    families
        .into_iter()
        .filter_map(|family| query_font(db, family, bold, italic))
        .find(|&id| {
            db.with_face_data(id, |data, index| {
                FontRef::from_index(data, index as usize).is_some_and(|face| draws(face, ch))
            })
            .unwrap_or(false)
        })
}

fn query_font(db: &fontdb::Database, family: &str, bold: bool, italic: bool) -> Option<fontdb::ID> {
    let families = [fontdb::Family::Name(family)];
    let query = fontdb::Query {
        families: &families,
        weight: if bold {
            fontdb::Weight::BOLD
        } else {
            fontdb::Weight::NORMAL
        },
        stretch: fontdb::Stretch::Normal,
        style: if italic {
            fontdb::Style::Italic
        } else {
            fontdb::Style::Normal
        },
    };
    db.query(&query)
}

/// Per-chart text policy, derived from `Config.draw_style`. Threaded
/// explicitly through every measure/draw entry point so layout and raster
/// always agree on glyph metrics.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum FontPolicy {
    /// Normal resolution: `RichText.font` family → registered fonts →
    /// system DB (native) → the default face (the bundled Liberation Sans
    /// with `font-sans`, otherwise the first registered family, then a
    /// system face on native). A character that face cannot draw falls back
    /// PER CHARACTER to registered faces, the bundled Liberation Sans, then
    /// system faces (native) that can.
    #[default]
    Standard,
    /// Sketch mode: every glyph the bundled handwritten face (Dewdrop Pen,
    /// in the segment's bold and italic style) covers is drawn with it —
    /// regardless of the configured family. Glyphs it lacks (CJK, …) fall
    /// back PER CHARACTER to the standard chain, so registered CJK fonts
    /// keep working inside sketch charts. Without the `font-handwritten`
    /// feature every glyph takes the standard chain.
    Handwritten,
}

impl FontPolicy {
    /// The font side of a draw style: sketch forces the handwritten face.
    pub fn for_style(style: &crate::config::DrawStyle) -> Self {
        match style {
            crate::config::DrawStyle::Sketch(_) => FontPolicy::Handwritten,
            _ => FontPolicy::Standard,
        }
    }

    /// The role a text in this policy asks for, which a
    /// [`FiggyError::NoFont`](crate::FiggyError::NoFont) names when no face
    /// can draw it.
    fn role(self) -> crate::FontRole {
        match self {
            FontPolicy::Standard => crate::FontRole::Sans,
            FontPolicy::Handwritten => crate::FontRole::Handwritten,
        }
    }
}

/// The bundled handwritten face (Dewdrop Pen) in the requested style,
/// parsed once per style; `None` without the `font-handwritten` feature.
fn handwritten_font(bold: bool, italic: bool) -> Option<FontRef<'static>> {
    #[cfg(feature = "font-handwritten")]
    {
        static REGULAR: OnceLock<FontRef<'static>> = OnceLock::new();
        static BOLD: OnceLock<FontRef<'static>> = OnceLock::new();
        static ITALIC: OnceLock<FontRef<'static>> = OnceLock::new();
        static BOLD_ITALIC: OnceLock<FontRef<'static>> = OnceLock::new();
        let cell = match (bold, italic) {
            (false, false) => &REGULAR,
            (true, false) => &BOLD,
            (false, true) => &ITALIC,
            (true, true) => &BOLD_ITALIC,
        };
        Some(*cell.get_or_init(|| bundled_face(handwritten_bytes(bold, italic))))
    }
    #[cfg(not(feature = "font-handwritten"))]
    {
        let _ = (bold, italic);
        None
    }
}

/// Resolve the font for ONE glyph under `policy`. The handwritten policy
/// checks the glyph's coverage first and falls back to the standard chain
/// per character. The standard chain is the family's resolved face, then,
/// when that face cannot draw the character, the per-character fallback
/// chain ([`fallback_font`]). A character no face can draw keeps the
/// primary face's `.notdef` box. `None` only when no face resolves at all:
/// no bundled face, no registered font and no system font; a drawing sink
/// then reports [`FiggyError::NoFont`](crate::FiggyError::NoFont)
/// ([`GlyphSink::no_font`]). Measurement and drawing both resolve glyphs
/// here, so layout and raster agree on the face.
fn glyph_font(
    policy: FontPolicy,
    family: &str,
    bold: bool,
    italic: bool,
    ch: char,
) -> Option<FontRef<'static>> {
    if policy == FontPolicy::Handwritten
        && let Some(hand) = handwritten_font(bold, italic)
        && draws(hand, ch)
    {
        return Some(hand);
    }
    let primary = resolve_font(family, bold, italic);
    if let Some(primary) = primary
        && draws(primary, ch)
    {
        return Some(primary);
    }
    fallback_font(ch, bold, italic).or(primary)
}

/// Face that draws `ch` when the primary face cannot, or `None` when no face
/// can. Decided once per (char, bold, italic) per thread per font
/// generation: a miss probes candidate faces, a repeat is one map lookup.
fn fallback_font(ch: char, bold: bool, italic: bool) -> Option<FontRef<'static>> {
    RESOLVED.with(|cell| {
        let mut cache = cell.borrow_mut();
        cache.revalidate();
        *cache
            .fallbacks
            .entry((ch, bold, italic))
            .or_insert_with(|| find_fallback(ch, bold, italic))
    })
}

/// The chain after the primary face: (a) runtime-registered faces, (b) the
/// bundled Liberation Sans of the same style (with `font-sans`), (c) the
/// bundled math face (with `font-math`), which holds the geometric shapes
/// Liberation Sans lacks, such as the open triangles of legend marks
/// (#824), (d) on native only, installed system faces. Anything resolvable
/// on every target (registered, bundled) therefore resolves identically on
/// native and wasm; installed system fonts are a native-only last resort,
/// consistent with family resolution, which already consults system fonts
/// on native. The registry and system face caches are locked one at a
/// time, never nested.
fn find_fallback(ch: char, bold: bool, italic: bool) -> Option<FontRef<'static>> {
    lookup_registered_fallback(ch, bold, italic)
        .or_else(|| embedded_font(bold, italic).filter(|face| draws(*face, ch)))
        .or_else(|| math_font::bundled_math_font().filter(|face| draws(*face, ch)))
        .or_else(|| lookup_system_fallback(ch, bold, italic))
}

/// A bundled font file as a face. Every bundled file is a single face whose
/// table directory is at offset 0 (`bundled_fonts_are_single_faces` checks
/// it), so the reference is built without a fallible parse; a corrupted
/// bundle would draw nothing instead of panicking.
#[cfg_attr(
    not(any(
        feature = "font-sans",
        feature = "font-math",
        feature = "font-handwritten",
        feature = "font-dashboard"
    )),
    allow(dead_code)
)]
pub(crate) fn bundled_face(data: &'static [u8]) -> FontRef<'static> {
    FontRef {
        data,
        offset: 0,
        key: swash::CacheKey::new(),
    }
}

/// Bundled Liberation Sans parsed exactly once — `FontRef::from_index`
/// mints a fresh `CacheKey` per call, and a stable key is what makes the
/// glyph caches below actually hit. `None` without the `font-sans` feature.
fn embedded_font(bold: bool, italic: bool) -> Option<FontRef<'static>> {
    #[cfg(feature = "font-sans")]
    {
        static REGULAR: OnceLock<FontRef<'static>> = OnceLock::new();
        static BOLD: OnceLock<FontRef<'static>> = OnceLock::new();
        static ITALIC: OnceLock<FontRef<'static>> = OnceLock::new();
        static BOLD_ITALIC: OnceLock<FontRef<'static>> = OnceLock::new();
        let cell = match (bold, italic) {
            (false, false) => &REGULAR,
            (true, false) => &BOLD,
            (false, true) => &ITALIC,
            (true, true) => &BOLD_ITALIC,
        };
        Some(*cell.get_or_init(|| bundled_face(embedded_bytes(bold, italic))))
    }
    #[cfg(not(feature = "font-sans"))]
    {
        let _ = (bold, italic);
        None
    }
}

/// The default face of a style, which an empty or unresolvable family
/// draws with: the bundled Liberation Sans (`font-sans`), otherwise the
/// first registered family, otherwise, on native, the system's sans-serif
/// family or the first system family in sorted order. `None` when there is
/// no face at all.
fn default_font(bold: bool, italic: bool) -> Option<FontRef<'static>> {
    embedded_font(bold, italic)
        .or_else(|| lookup_registered_default(bold, italic))
        .or_else(|| lookup_system_default(bold, italic))
}

/// The first registered family, in registration order, whose regular face
/// `pick` accepts, and what it returns.
fn first_registered_face<T>(mut pick: impl FnMut(FontRef<'static>) -> Option<T>) -> Option<T> {
    let fonts = font_registry().fonts.load();
    fonts
        .fallback_families
        .iter()
        .find_map(|family| pick(fonts.lookup(family, false, false)?))
}

fn lookup_registered_default(bold: bool, italic: bool) -> Option<FaceBacking> {
    let fonts = font_registry().fonts.load();
    let family = fonts.fallback_families.first()?;
    fonts.lookup(family, bold, italic)
}

#[cfg(not(target_arch = "wasm32"))]
fn lookup_system_default(bold: bool, italic: bool) -> Option<FaceBacking> {
    let db = font_db();
    let families = [fontdb::Family::SansSerif];
    let query = fontdb::Query {
        families: &families,
        weight: if bold {
            fontdb::Weight::BOLD
        } else {
            fontdb::Weight::NORMAL
        },
        stretch: fontdb::Stretch::Normal,
        style: if italic {
            fontdb::Style::Italic
        } else {
            fontdb::Style::Normal
        },
    };
    let id = db.query(&query).or_else(|| {
        let first = system_fallback_families().first()?;
        query_font(db, first, bold, italic)
    })?;
    system_face_backing(id)
}

#[cfg(target_arch = "wasm32")]
fn lookup_system_default(_bold: bool, _italic: bool) -> Option<FaceBacking> {
    None
}

/// Bumped when `register_font_bytes` accepts previously unseen file contents.
/// Exact duplicate registration is idempotent. Thread-local resolution caches
/// compare against this value and clear themselves, so a newly registered
/// family wins over a previously cached fallback on every thread without
/// cross-thread locking on the hot path.
static FONT_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Current runtime-font content stamp for renderer cache invalidation.
pub(crate) fn font_generation() -> u64 {
    FONT_GENERATION.load(std::sync::atomic::Ordering::Acquire)
}

thread_local! {
    /// Resolved `FontRef` per (family, bold, italic) and fallback face per
    /// (char, bold, italic), per thread — the hot path of measure/draw
    /// (called per segment, including during pointer hit-testing) stays
    /// lock-free. Stable backing bytes are cached by fontdb face id in the
    /// process-wide registered/system face caches, so thread-local misses
    /// reuse the same backing instead of copying it.
    static RESOLVED: RefCell<ResolvedFontCache> = RefCell::new(ResolvedFontCache::new());
}

/// The parsed face for a system face id. Family lookups and fallback
/// decisions share it, so a system file's bytes are copied at most once
/// however many faces, families, characters or threads resolve to it.
#[cfg(not(target_arch = "wasm32"))]
fn system_face_backing(id: fontdb::ID) -> Option<FaceBacking> {
    system_fonts().backing(id)
}

#[cfg(not(target_arch = "wasm32"))]
fn lookup_system_font(family: &str, bold: bool, italic: bool) -> Option<FaceBacking> {
    system_face_backing(query_font(font_db(), family, bold, italic)?)
}

#[cfg(target_arch = "wasm32")]
fn lookup_system_font(_family: &str, _bold: bool, _italic: bool) -> Option<FaceBacking> {
    None
}

/// System family names (the first name each face reports) in sorted order,
/// so the fallback choice does not depend on font install order. Computed
/// once: the system database never changes after its scan.
#[cfg(not(target_arch = "wasm32"))]
fn system_fallback_families() -> &'static [&'static str] {
    static FAMILIES: OnceLock<Vec<&'static str>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let mut families: Vec<&'static str> = font_db()
            .faces()
            .filter_map(|face| face.families.first().map(|(name, _)| name.as_str()))
            .collect();
        families.sort_unstable();
        families.dedup();
        families
    })
}

/// System face that draws `ch`. Probing runs without the face cache lock:
/// the database never changes after its scan, and only the chosen face is
/// copied.
#[cfg(not(target_arch = "wasm32"))]
fn lookup_system_fallback(ch: char, bold: bool, italic: bool) -> Option<FaceBacking> {
    let families = system_fallback_families().iter().copied();
    system_face_backing(first_face_drawing(font_db(), families, ch, bold, italic)?)
}

#[cfg(target_arch = "wasm32")]
fn lookup_system_fallback(_ch: char, _bold: bool, _italic: bool) -> Option<FaceBacking> {
    None
}

/// Resolve a family's primary face, falling back to the default face
/// ([`default_font`]). Characters the face cannot draw are handled per
/// glyph by [`glyph_font`]. `None` only when no face resolves at all.
/// 1) If `family` is non-empty, query runtime-registered fonts (all targets),
///    then the system font database (native only).
/// 2) Otherwise (or on miss), return the default face of the style.
fn resolve_font(family: &str, bold: bool, italic: bool) -> Option<FontRef<'static>> {
    if family.is_empty()
        && let Some(embedded) = embedded_font(bold, italic)
    {
        return Some(embedded);
    }
    RESOLVED.with(|cell| {
        let mut cache = cell.borrow_mut();
        cache.revalidate();
        let style = usize::from(bold) | usize::from(italic) << 1;
        if let Some(hit) = cache.fonts.get(family).and_then(|styles| styles[style]) {
            return hit;
        }
        let resolved = (!family.is_empty())
            .then(|| {
                lookup_registered_font(family, bold, italic)
                    .or_else(|| lookup_system_font(family, bold, italic))
            })
            .flatten()
            .or_else(|| default_font(bold, italic));
        cache.fonts.entry(family.to_string()).or_default()[style] = Some(resolved);
        resolved
    })
}

// Glyph primitives (swash) — everything below is cached per glyph because the
// decoration layer re-rasterizes on every interaction frame. Without caching,
// each glyph re-parses font tables and rebuilds a hinting `Scaler` per frame,
// which is what dominated the raster cost (measured ~4 ms/frame for a
// labelled panel; cached it drops to table lookups + blits).

/// Per-glyph extents in skia's y-down baseline convention:
/// `ink_top` is negative above the baseline, `ink_bottom` positive below.
#[derive(Clone, Copy)]
struct GlyphExtents {
    advance: f32,
    ink_top: f32,
    ink_bottom: f32,
    /// Horizontal ink extent from the pen (the math layout keeps every
    /// glyph's ink inside the measured box); both 0 for a glyph without ink.
    ink_left: f32,
    ink_right: f32,
}

impl GlyphExtents {
    /// The extents of a glyph no face draws (#525): no advance, no ink.
    const EMPTY: Self = Self {
        advance: 0.0,
        ink_top: 0.0,
        ink_bottom: 0.0,
        ink_left: 0.0,
        ink_right: 0.0,
    };
}

/// Rendered glyph alpha mask. `left`/`top` are the pen-relative placement
/// (top positive above the baseline, swash convention).
struct GlyphMask {
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    data: Box<[u8]>,
}

/// Metrics key: the face, the size's bits and the glyph id. Keyed by glyph
/// id rather than character, so a glyph no character maps to (a size
/// variant, a stretchy piece, a script alternate) shares the caches; the
/// character entry points map through the face's charmap first.
type MetricsKey = (swash::CacheKey, u32, u16);
/// Mask key: face, size, glyph, horizontal subpixel bin (quarter-pixel
/// phases) and hinting.
/// A glyph mask's key: face, size bits, glyph, quarter-pixel phase,
/// hinting, and the outline stroke width in render pixels as bits (#357;
/// `0` for the plain fill).
type MaskKey = (swash::CacheKey, u32, u16, u8, bool, u32);

/// The largest glyph size in pixels the raster draws. A glyph mask holds
/// about `size²` bytes, so this bounds one mask at about 16 MiB; a larger
/// glyph is rejected with an error instead of allocating gigabytes (#152).
pub(crate) const MAX_GLYPH_PX: f32 = 4096.0;

/// Mask bytes one thread's glyph mask cache holds before it is cleared. The
/// caches are keyed by exact pixel size, so a canvas redrawn at a changing
/// display scale would otherwise add a full set of masks per scale (#152).
const MASK_CACHE_BUDGET_BYTES: usize = 64 << 20;

/// Entries one thread's glyph metrics cache holds before it is cleared.
const METRICS_CACHE_MAX_ENTRIES: usize = 65_536;

thread_local! {
    static SCALE_CTX: RefCell<ScaleContext> = RefCell::new(ScaleContext::new());
    static METRICS_CACHE: RefCell<HashMap<MetricsKey, GlyphExtents>> =
        RefCell::new(HashMap::new());
    static MASK_CACHE: RefCell<MaskCache> = RefCell::new(MaskCache::default());
}

/// The glyph masks of one thread and the bytes they hold. Thread-local, so
/// it needs no lock; past [`MASK_CACHE_BUDGET_BYTES`] it is cleared.
#[derive(Default)]
struct MaskCache {
    masks: HashMap<MaskKey, Option<GlyphMask>>,
    bytes: usize,
}

impl MaskCache {
    /// Room for a mask of `bytes`: the cache is cleared when it would pass
    /// its budget.
    fn make_room(&mut self, bytes: usize) {
        if self.bytes.saturating_add(bytes) > MASK_CACHE_BUDGET_BYTES {
            self.masks.clear();
            self.bytes = 0;
        }
    }
}

/// True for the bundled handwritten face (any style). It rasterizes with
/// two deviations from the standard faces:
/// - UNHINTED — grid-fitting visibly disfigures the face's irregular pen
///   strokes into lumpy outlines; unhinted keeps the drawn shapes smooth.
/// - Slightly EMBOLDENED — the face is thin at chart label sizes, and the
///   sketch stroker draws lines with pen body; a small synthetic embolden
///   gives the glyphs the same ink weight.
fn is_handwritten(font: FontRef<'static>) -> bool {
    [(false, false), (true, false), (false, true), (true, true)]
        .into_iter()
        .any(|(bold, italic)| handwritten_font(bold, italic).is_some_and(|h| h.key == font.key))
}

/// Hinting (TrueType grid-fitting) is small-text technology: above this
/// size it adds nothing visually, but it still EXECUTES the font's hint
/// bytecode per (glyph, ppem) — and exotic hint programs in system fonts
/// can catastrophically displace outline points at specific pixel sizes
/// (field report: macOS-resolved font blew up 'e'/'t' to several times
/// their size at font_size 51 / retina 102 only; FreeType tracks the same
/// class upstream). Cutting hinting off above the threshold removes the
/// bug class for every font; chart labels stay below it and keep their
/// grid fit.
const HINT_MAX_SIZE_PX: f32 = 32.0;

fn font_hinting(font: FontRef<'static>, size: f32) -> bool {
    !is_handwritten(font) && size <= HINT_MAX_SIZE_PX
}

/// Whether a glyph of `font` drawn at `size` pixels, in a drawing of
/// `pixel_scale` pixels per logical pixel, is hinted when painted (#357):
/// the one decision every raster and outline of a glyph reads. Grid
/// fitting is per pixel grid, so a glyph hinted at two scales snaps
/// differently at each and a 2x drawing would not be the 1x drawing
/// scaled. Glyphs are therefore hinted only in a 1x drawing: base text up
/// to [`HINT_MAX_SIZE_PX`] ([`font_hinting`]); a glyph at a script
/// position (`script`: a superscript or subscript segment, or a math leaf
/// in script or scriptscript style) never. Every other scale draws
/// unhinted outlines. Hinting changes pixels only: every measurement the
/// layout reads (advances and ink extents) is unhinted
/// ([`glyph_extents_id`]), so positions are the same at every scale.
pub(crate) fn glyph_hinting(
    font: FontRef<'static>,
    size: f32,
    pixel_scale: f32,
    script: bool,
) -> bool {
    // The tolerance test draws the earlier, hinted scripts beside these.
    #[cfg(test)]
    if tests::SCRIPTS_HINTED.with(std::cell::Cell::get) {
        return font_hinting(font, size);
    }
    pixel_scale == 1.0 && !script && font_hinting(font, size)
}

/// Synthetic embolden strength (px) for the handwritten face — ~2% of the
/// font size, i.e. ≈0.4 px at typical label sizes.
fn font_embolden(font: FontRef<'static>, size: f32) -> f32 {
    if is_handwritten(font) {
        size * 0.02
    } else {
        0.0
    }
}

fn glyph_extents(font: FontRef<'static>, size: f32, ch: char) -> GlyphExtents {
    glyph_extents_id(font, size, font.charmap().map(ch))
}

/// [`glyph_extents`] of glyph id `glyph` of `font`.
fn glyph_extents_id(font: FontRef<'static>, size: f32, glyph: u16) -> GlyphExtents {
    let key = (font.key, size.to_bits(), glyph);
    if let Some(hit) = METRICS_CACHE.with(|c| c.borrow().get(&key).copied()) {
        return hit;
    }
    let advance = font.glyph_metrics(&[]).scale(size).advance_width(glyph);
    let (ink_top, ink_bottom, ink_left, ink_right) = SCALE_CTX.with(|cx| {
        let mut cx = cx.borrow_mut();
        // Unhinted: the layout's measurement does not depend on the grid
        // a scale fits glyphs to (#357); hinting changes pixels only.
        let mut scaler = cx.builder(font).size(size).hint(false).build();
        match scaler.scale_outline(glyph) {
            // zeno bounds are y-up; flip into the y-down baseline convention.
            Some(outline) => {
                let b = outline.bounds();
                (-b.max.y, -b.min.y, b.min.x, b.max.x)
            }
            None => (0.0, 0.0, 0.0, 0.0),
        }
    });
    let extents = GlyphExtents {
        advance,
        ink_top,
        ink_bottom,
        ink_left,
        ink_right,
    };
    METRICS_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        if cache.len() >= METRICS_CACHE_MAX_ENTRIES {
            cache.clear();
        }
        cache.insert(key, extents);
    });
    extents
}

/// Rasterize (or fetch) the glyph mask for a quarter-pixel horizontal phase
/// and hand it to `use_mask`. AA happens exactly once, here in swash — the
/// subpixel offset is baked into the rasterization instead of resampling the
/// finished mask, which is what kept text crisp under skia. A size above
/// [`MAX_GLYPH_PX`] (or not a number) is an error, nothing is rasterized.
#[cfg(test)]
fn with_glyph_mask_id(
    font: FontRef<'static>,
    size: f32,
    glyph: u16,
    xbin: u8,
    hint: bool,
    use_mask: impl FnOnce(&GlyphMask),
) -> crate::Result<()> {
    with_glyph_mask_stroked(font, size, glyph, xbin, hint, 0.0, use_mask)
}

/// [`with_glyph_mask_id`] for the glyph stroked `stroke` render pixels wide
/// along its outline (#357), centred on its edge; `0` is the plain fill.
/// The stroked mask has its own cache key.
#[allow(clippy::too_many_arguments)]
fn with_glyph_mask_stroked(
    font: FontRef<'static>,
    size: f32,
    glyph: u16,
    xbin: u8,
    hint: bool,
    stroke: f32,
    use_mask: impl FnOnce(&GlyphMask),
) -> crate::Result<()> {
    if !(size <= MAX_GLYPH_PX) {
        return Err(crate::FiggyError::InvalidConfig {
            field: "font size",
            kind: crate::RuleKind::GlyphTooLarge,
        });
    }
    let stroke = if stroke.is_finite() && stroke > 0.0 {
        stroke
    } else {
        0.0
    };
    let key = (
        font.key,
        size.to_bits(),
        glyph,
        xbin,
        hint,
        stroke.to_bits(),
    );
    MASK_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if !cache.masks.contains_key(&key) {
            let mask = SCALE_CTX.with(|cx| {
                let mut cx = cx.borrow_mut();
                let mut scaler = cx.builder(font).size(size).hint(hint).build();
                let mut render = Render::new(&[Source::Outline]);
                render.offset(swash::zeno::Vector::new(xbin as f32 * 0.25, 0.0));
                let embolden = font_embolden(font, size);
                if embolden > 0.0 {
                    render.embolden(embolden);
                }
                let mut style = swash::zeno::Stroke::new(stroke);
                style.join(swash::zeno::Join::Round);
                if stroke > 0.0 {
                    render.style(&style);
                }
                render.render(&mut scaler, glyph).and_then(|image| {
                    let p = image.placement;
                    if p.width == 0 || p.height == 0 {
                        return None;
                    }
                    Some(GlyphMask {
                        left: p.left,
                        top: p.top,
                        width: p.width,
                        height: p.height,
                        data: image.data.into_boxed_slice(),
                    })
                })
            });
            let bytes = mask.as_ref().map_or(0, |mask| mask.data.len());
            cache.make_room(bytes);
            cache.bytes = cache.bytes.saturating_add(bytes);
            cache.masks.insert(key, mask);
        }
        if let Some(Some(mask)) = cache.masks.get(&key) {
            use_mask(mask);
        }
    });
    Ok(())
}

/// The outline of glyph id `glyph` of `font` at `size`, in pixels relative
/// to its pen, y down, handed to `out` segment by segment: what the mask of
/// [`with_glyph_mask_id`] covers, from the same scaler with the same hinting
/// and synthetic embolden, without the mask's subpixel phase. Quadratic
/// segments come out as the equal cubics. A glyph without an outline hands
/// out nothing.
pub(crate) fn glyph_outline(
    font: FontRef<'static>,
    glyph: u16,
    size: f32,
    hint: bool,
    out: &mut dyn FnMut(crate::sketch::PathSegment),
) {
    use crate::sketch::PathSegment;
    use swash::zeno::Verb;
    SCALE_CTX.with(|cx| {
        let mut cx = cx.borrow_mut();
        let mut scaler = cx.builder(font).size(size).hint(hint).build();
        let Some(mut outline) = scaler.scale_outline(glyph) else {
            return;
        };
        let embolden = font_embolden(font, size);
        if embolden > 0.0 {
            outline.embolden(embolden, embolden);
        }
        // zeno outlines are y-up; flip into the y-down pixel convention.
        let flip = |p: &swash::zeno::Point| (p.x, -p.y);
        let points = outline.points();
        let mut next = 0;
        let mut current = (0.0f32, 0.0f32);
        for verb in outline.verbs() {
            match verb {
                Verb::MoveTo => {
                    current = flip(&points[next]);
                    next += 1;
                    out(PathSegment::Move(current));
                }
                Verb::LineTo => {
                    current = flip(&points[next]);
                    next += 1;
                    out(PathSegment::Line(current));
                }
                Verb::CurveTo => {
                    let (c1, c2, p) = (
                        flip(&points[next]),
                        flip(&points[next + 1]),
                        flip(&points[next + 2]),
                    );
                    next += 3;
                    current = p;
                    out(PathSegment::Cubic(c1, c2, p));
                }
                Verb::QuadTo => {
                    let (q, p) = (flip(&points[next]), flip(&points[next + 1]));
                    next += 2;
                    let c1 = (
                        current.0 + (q.0 - current.0) * (2.0 / 3.0),
                        current.1 + (q.1 - current.1) * (2.0 / 3.0),
                    );
                    let c2 = (
                        p.0 + (q.0 - p.0) * (2.0 / 3.0),
                        p.1 + (q.1 - p.1) * (2.0 / 3.0),
                    );
                    current = p;
                    out(PathSegment::Cubic(c1, c2, p));
                }
                Verb::Close => out(PathSegment::Close),
            }
        }
    });
}

/// Rasterize glyph id `glyph` of `font` and blit it with `color` at
/// (`pen_x`, `baseline`).
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn draw_glyph(
    canvas: &mut Canvas,
    font: FontRef<'static>,
    size: f32,
    glyph: u16,
    hint: bool,
    pen_x: f32,
    baseline: f32,
    color: &Color,
) -> crate::Result<()> {
    draw_glyph_stroked(canvas, font, size, glyph, hint, pen_x, baseline, color, 0.0)
}

/// [`draw_glyph`] of the glyph stroked `stroke` render pixels wide along its
/// outline (#357); `0` draws the fill.
#[allow(clippy::too_many_arguments)]
fn draw_glyph_stroked(
    canvas: &mut Canvas,
    font: FontRef<'static>,
    size: f32,
    glyph: u16,
    hint: bool,
    pen_x: f32,
    baseline: f32,
    color: &Color,
    stroke: f32,
) -> crate::Result<()> {
    match canvas.orthogonal_text_transform() {
        // Crisp path: snap to the pixel grid, carry the sub-pixel x phase
        // into the rasterizer, and blit without any filtering.
        Some((turn, tx, ty)) => {
            let gx = pen_x + tx;
            // Half-up snapping is invariant under integer translation, including
            // the negative local coordinates of a rotated canvas.
            let gy = (baseline + ty + 0.5).floor() as i32;
            let mut ix = gx.floor() as i32;
            let mut xbin = ((gx - gx.floor()) * 4.0).round() as u8;
            if xbin == 4 {
                xbin = 0;
                ix += 1;
            }
            with_glyph_mask_stroked(font, size, glyph, xbin, hint, stroke, |m| {
                canvas.blit_mask_orthogonal(
                    ix + m.left,
                    gy - m.top,
                    m.width,
                    m.height,
                    &m.data,
                    color,
                    turn,
                );
            })
        }
        // General transforms (non-right-angle rotation or scaling) retain
        // the filtered fallback. Axis titles use the crisp path above.
        None => with_glyph_mask_stroked(font, size, glyph, 0, hint, stroke, |m| {
            canvas.draw_mask(
                pen_x + m.left as f32,
                baseline - m.top as f32,
                m.width,
                m.height,
                &m.data,
                color,
            );
        }),
    }
}

// Rendering coefficients.

const UNDERLINE_THICKNESS_RATIO: f32 = 0.06;
const UNDERLINE_Y_OFFSET_RATIO: f32 = 0.1; // below baseline
// Rule segments (legend line marks): bar center sits where dash glyphs put
// their ink (~0.3 em above the baseline) so rules and shape glyphs align.
const RULE_Y_RATIO: f32 = 0.3; // above baseline
// Fill band under a rule (legend mark of a filled line series): from the
// rule's center down to this many em above the baseline, so it stays inside
// the glyph ascent and never changes the line's measured extents.
const RULE_BAND_BOTTOM_RATIO: f32 = 0.05;

// Line splitting — a `'\n'` segment ends the current line. Both drawing and
// measurement share this so multi-line text (legend labels, titles) lays out
// identically everywhere.

fn split_lines(rt: &RichText) -> Vec<&[RichSegment]> {
    let mut lines = Vec::new();
    let mut start = 0;
    for (i, seg) in rt.segments.iter().enumerate() {
        if seg.text == '\n' {
            lines.push(&rt.segments[start..i]);
            start = i + 1;
        }
    }
    lines.push(&rt.segments[start..]);
    lines
}

/// Cells of one line, split at `'\t'` segments (the separators themselves
/// are never rendered). A line without tabs is one cell.
fn split_cells(line: &[RichSegment]) -> Vec<&[RichSegment]> {
    let mut cells = Vec::new();
    let mut start = 0;
    for (i, seg) in line.iter().enumerate() {
        if seg.text == '\t' {
            cells.push(&line[start..i]);
            start = i + 1;
        }
    }
    cells.push(&line[start..]);
    cells
}

/// Tab-column layout shared by measure + draw. `'\t'` behaves like a table
/// column separator: column k is as wide as the widest cell k across every
/// line of the document. This is what gives legends equal-width symbol
/// fields — labels behind `—` and `–●–` start at the same x.
struct DocLayout<'a> {
    line_cells: Vec<Vec<&'a [RichSegment]>>,
    /// Per line: ascent/descent = max over its cells, width = end of the
    /// last cell in column coordinates.
    line_metrics: Vec<TextMetrics>,
    col_starts: Vec<f32>,
}

fn layout_doc(rt: &RichText, policy: FontPolicy) -> DocLayout<'_> {
    let line_cells: Vec<Vec<&[RichSegment]>> =
        split_lines(rt).into_iter().map(split_cells).collect();

    let cell_metrics: Vec<Vec<TextMetrics>> = line_cells
        .iter()
        .map(|cells| {
            cells
                .iter()
                .map(|c| place_cell(&mut MeasureSink, c, rt, (0.0, 0.0), policy))
                .collect()
        })
        .collect();

    let n_cols = line_cells.iter().map(|c| c.len()).max().unwrap_or(1);
    let mut col_starts = Vec::with_capacity(n_cols);
    let mut acc = 0.0f32;
    for k in 0..n_cols {
        col_starts.push(acc);
        let col_w = cell_metrics
            .iter()
            .filter_map(|m| m.get(k))
            .map(|m| m.width)
            .fold(0.0, f32::max);
        acc += col_w;
    }

    let line_metrics = cell_metrics
        .iter()
        .map(|cells| {
            let last = cells.len().saturating_sub(1);
            let width = col_starts.get(last).copied().unwrap_or(0.0)
                + cells.last().map(|m| m.width).unwrap_or(0.0);
            let ascent = cells.iter().map(|m| m.ascent).fold(0.0, f32::max);
            let descent = cells.iter().map(|m| m.descent).fold(0.0, f32::max);
            TextMetrics {
                width,
                ascent,
                descent,
            }
        })
        .collect();

    DocLayout {
        line_cells,
        line_metrics,
        col_starts,
    }
}

/// Width of the whole block: its widest line. Measurement reports it, and
/// drawing aligns every line inside it, so the two cannot disagree.
fn block_width(line_metrics: &[TextMetrics]) -> f32 {
    line_metrics.iter().map(|m| m.width).fold(0.0, f32::max)
}

/// The least ink gap between two lines, in font sizes (#272): what a line
/// taller than the nominal line height keeps from its neighbour, as TeX's
/// `\lineskip` does, so a display formula's limits never touch the next
/// line. Ordinary lines already keep about this much at the nominal height
/// (a cap over a descender), so it moves only a taller line.
const LINE_SKIP_EM: f32 = 0.2;

/// Baseline-to-baseline advance between two lines. Ink envelopes alone make
/// descender-less lines collapse together, so clamp to a nominal line height
/// derived from the font size; a line whose ink reaches past it keeps
/// [`LINE_SKIP_EM`] clear of its neighbour. A text that sets its line
/// height (`RichText::line_height_em`, #825) advances by that height, and
/// only a line whose ink would overlap its neighbour's moves further, to
/// touching. Shared by draw + measure.
fn line_advance(prev: &TextMetrics, this: &TextMetrics, rt: &RichText) -> f32 {
    let ink = prev.descent + this.ascent;
    match rt.line_height_em {
        Some(height) => ink.max(rt.font_size * height),
        None => (ink + rt.font_size * LINE_SKIP_EM).max(rt.font_size * 1.15),
    }
}

/// Where the glyphs and rules of a laid-out cell go. The canvas sink paints
/// them; the measuring sink drops them, so measurement and drawing run the
/// same placement ([`place_cell`]) and cannot disagree. A glyph is named by
/// its face and glyph id, so size variants, stretchy pieces and script
/// alternates, which no character maps to, place like any other glyph.
pub(crate) trait GlyphSink {
    /// Whether the sink paints. The measuring sink does not, and placement
    /// skips work that only produces pixels (dash patterns, the second pass
    /// of a math node).
    fn paints(&self) -> bool;
    /// Glyph `glyph` of `font` at `size`, its pen at `pen` (left, baseline).
    /// `script` says whether it sits at a script position; a painting sink
    /// decides its hinting from it, the glyph's size and its own pixel scale
    /// ([`glyph_hinting`]).
    fn glyph(
        &mut self,
        font: FontRef<'static>,
        glyph: u16,
        size: f32,
        script: bool,
        pen: (f32, f32),
        color: &Color,
    );
    /// The character the next [`Self::glyph`] draws (#793): called by the
    /// text placements, one character per glyph, so a vector export can
    /// write the glyph as that text. A math layout's glyphs (stretched
    /// delimiters, radicals, assembled parts) are drawn without it and stay
    /// outlines. Only the vector sink keeps it.
    fn source_char(&mut self, _ch: char) {}
    /// Whether what follows is drawn for a rule segment (#951): the
    /// painting passes of a cell with rules ([`place_cell`]) draw its rules
    /// first. Other sinks ignore it.
    fn rule_scope(&mut self, _on: bool) {}
    /// The ring of a legend mark (#921): glyph `glyph` grown by `reach`
    /// past its edge, filled in `color`, handed before the glyph itself so
    /// the glyph is drawn over it. A sink that neither paints nor records
    /// ink ignores it.
    #[allow(clippy::too_many_arguments)]
    fn glyph_ring(
        &mut self,
        _font: FontRef<'static>,
        _glyph: u16,
        _size: f32,
        _script: bool,
        _pen: (f32, f32),
        _color: &Color,
        _reach: f32,
    ) {
    }
    /// A filled rectangle: rules, dashes, bands, underlines, fraction bars.
    fn rect(&mut self, rect: RectF, color: &Color);
    /// A filled convex polygon through `points`: the lines and dots of a
    /// legend swatch's fill pattern (#790). Not outlined: the swatch glyph
    /// under it carries the text outline.
    fn polygon(&mut self, points: &[(f32, f32)], color: &Color);
    /// No face can draw a glyph of `role` (#525): no bundled face, no
    /// registered font and no system font resolves, or a formula has no
    /// math face. A painting sink records
    /// [`FiggyError::NoFont`](crate::FiggyError::NoFont) and its draw
    /// returns it; a measuring sink ignores it and the glyph measures empty.
    fn no_font(&mut self, role: crate::FontRole);
}

/// The sink of [`measure_rich_text`]: places nothing.
struct MeasureSink;

impl GlyphSink for MeasureSink {
    fn paints(&self) -> bool {
        false
    }
    fn glyph(&mut self, _: FontRef<'static>, _: u16, _: f32, _: bool, _: (f32, f32), _: &Color) {}
    fn rect(&mut self, _: RectF, _: &Color) {}
    fn polygon(&mut self, _: &[(f32, f32)], _: &Color) {}
    fn no_font(&mut self, _: crate::FontRole) {}
}

/// The sink of [`CpuTextMeasure::ink_boxes`] (#357): hands each glyph's
/// tight ink box (its pen plus its outline's bounds) and each rule's
/// rectangle; paints nothing.
struct InkSink<'a>(&'a mut dyn FnMut(RectF));

impl GlyphSink for InkSink<'_> {
    fn paints(&self) -> bool {
        false
    }
    fn glyph(
        &mut self,
        font: FontRef<'static>,
        glyph: u16,
        size: f32,
        _: bool,
        pen: (f32, f32),
        _: &Color,
    ) {
        let g = glyph_extents_id(font, size, glyph);
        if g.ink_right > g.ink_left && g.ink_bottom > g.ink_top {
            (self.0)(RectF {
                x: pen.0 + g.ink_left,
                y: pen.1 + g.ink_top,
                width: g.ink_right - g.ink_left,
                height: g.ink_bottom - g.ink_top,
            });
        }
    }
    fn glyph_ring(
        &mut self,
        font: FontRef<'static>,
        glyph: u16,
        size: f32,
        _: bool,
        pen: (f32, f32),
        _: &Color,
        reach: f32,
    ) {
        let g = glyph_extents_id(font, size, glyph);
        if g.ink_right > g.ink_left && g.ink_bottom > g.ink_top {
            (self.0)(RectF {
                x: pen.0 + g.ink_left - reach,
                y: pen.1 + g.ink_top - reach,
                width: g.ink_right - g.ink_left + 2.0 * reach,
                height: g.ink_bottom - g.ink_top + 2.0 * reach,
            });
        }
    }
    fn rect(&mut self, r: RectF, _: &Color) {
        (self.0)(r);
    }
    fn polygon(&mut self, points: &[(f32, f32)], _: &Color) {
        if let Some(r) = polygon_bounds(points) {
            (self.0)(r);
        }
    }
    fn no_font(&mut self, _: crate::FontRole) {}
}

/// The bounding box of `points`, `None` for none or a non-finite point.
pub(crate) fn polygon_bounds(points: &[(f32, f32)]) -> Option<RectF> {
    if points.is_empty() || points.iter().any(|(x, y)| !x.is_finite() || !y.is_finite()) {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y) in points {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    Some(RectF {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    })
}

/// The sink of [`draw_rich_text`]: paints onto the canvas. Its third field
/// is the pixel scale the text's sizes carry (pixels per logical pixel),
/// from which each glyph's hinting is decided ([`glyph_hinting`]). The first glyph that cannot be rasterized
/// stops the painting of glyphs, and its error is what the draw returns
/// ([`Self::finish`]).
struct CanvasSink<'a>(&'a mut Canvas, Option<crate::FiggyError>, f32);

impl<'a> CanvasSink<'a> {
    /// A sink drawing text whose sizes carry `pixel_scale` pixels per
    /// logical pixel.
    fn at(canvas: &'a mut Canvas, pixel_scale: f32) -> Self {
        Self(canvas, None, pixel_scale)
    }

    fn finish(self) -> crate::Result<()> {
        match self.1 {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

impl GlyphSink for CanvasSink<'_> {
    fn paints(&self) -> bool {
        true
    }
    fn glyph(
        &mut self,
        font: FontRef<'static>,
        glyph: u16,
        size: f32,
        script: bool,
        pen: (f32, f32),
        color: &Color,
    ) {
        if self.1.is_some() {
            return;
        }
        let hint = glyph_hinting(font, size, self.2, script);
        if let Err(error) = draw_glyph(self.0, font, size, glyph, hint, pen.0, pen.1, color) {
            self.1 = Some(error);
        }
    }
    /// The glyph's mask stroked `2 * reach` wide, centred on its edge, as
    /// the text outline (#357) is.
    fn glyph_ring(
        &mut self,
        font: FontRef<'static>,
        glyph: u16,
        size: f32,
        script: bool,
        pen: (f32, f32),
        color: &Color,
        reach: f32,
    ) {
        if self.1.is_some() {
            return;
        }
        let hint = glyph_hinting(font, size, self.2, script);
        if let Err(error) = draw_glyph_stroked(
            self.0,
            font,
            size,
            glyph,
            hint,
            pen.0,
            pen.1,
            color,
            2.0 * reach,
        ) {
            self.1 = Some(error);
        }
    }
    fn rect(&mut self, r: RectF, color: &Color) {
        self.0.draw_rect(
            r.x,
            r.y,
            r.width,
            r.height,
            &crate::raster::Paint::fill(color),
        );
    }
    fn polygon(&mut self, points: &[(f32, f32)], color: &Color) {
        self.0
            .fill_polygon(points, &crate::raster::Paint::fill(color));
    }
    fn no_font(&mut self, role: crate::FontRole) {
        self.1.get_or_insert(crate::FiggyError::NoFont { role });
    }
}

/// The outline pass of a text block (#357): every glyph stroked `.2`
/// render pixels wide (twice the outline's reach, centred on the edge, so
/// the fill drawn after covers the inner half) and every rule grown by the
/// reach, all in the outline colour `.3`. Errors as [`CanvasSink`].
struct OutlineCanvasSink<'a>(&'a mut Canvas, Option<crate::FiggyError>, f32, Color, f32);

impl GlyphSink for OutlineCanvasSink<'_> {
    fn paints(&self) -> bool {
        true
    }
    fn glyph(
        &mut self,
        font: FontRef<'static>,
        glyph: u16,
        size: f32,
        script: bool,
        pen: (f32, f32),
        _: &Color,
    ) {
        if self.1.is_some() {
            return;
        }
        let hint = glyph_hinting(font, size, self.4, script);
        let (color, stroke) = (self.3, self.2);
        if let Err(error) = draw_glyph_stroked(
            self.0, font, size, glyph, hint, pen.0, pen.1, &color, stroke,
        ) {
            self.1 = Some(error);
        }
    }
    fn rect(&mut self, r: RectF, _: &Color) {
        let reach = self.2 / 2.0;
        self.0.draw_rect(
            r.x - reach,
            r.y - reach,
            r.width + 2.0 * reach,
            r.height + 2.0 * reach,
            &crate::raster::Paint::fill(&self.3),
        );
    }
    fn polygon(&mut self, _: &[(f32, f32)], _: &Color) {}
    fn no_font(&mut self, role: crate::FontRole) {
        self.1.get_or_insert(crate::FiggyError::NoFont { role });
    }
}

/// The outline of [`draw_rich_text_at`] (#357): every glyph and rule of
/// `rt` at `origin` stroked in `outline.color`, reaching `outline.width`
/// canvas pixels past the glyph edges. Drawn before the text.
pub(crate) fn draw_rich_text_outline_at(
    canvas: &mut Canvas,
    rt: &RichText,
    origin: (f32, f32),
    policy: FontPolicy,
    pixel_scale: f32,
    outline: model::internal::sink::TextOutline,
) -> crate::Result<()> {
    let mut sink = OutlineCanvasSink(
        canvas,
        None,
        2.0 * outline.width,
        outline.color,
        pixel_scale,
    );
    place_rich_text(&mut sink, rt, origin, policy);
    match sink.1 {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// The outline of [`draw_plain_text_at`] (#357), as
/// [`draw_rich_text_outline_at`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_plain_text_outline_at(
    canvas: &mut Canvas,
    text: &str,
    origin: (f32, f32),
    family: &str,
    size: f32,
    bold: bool,
    italic: bool,
    policy: FontPolicy,
    pixel_scale: f32,
    outline: model::internal::sink::TextOutline,
) -> crate::Result<()> {
    let mut sink = OutlineCanvasSink(
        canvas,
        None,
        2.0 * outline.width,
        outline.color,
        pixel_scale,
    );
    place_plain_text(
        &mut sink,
        text,
        origin,
        outline.color,
        family,
        size,
        bold,
        italic,
        policy,
    );
    match sink.1 {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// Place one cell (a line, or a tab-column cell of it) with its first pen
/// at `origin` (left, baseline) into `sink`, and return its envelope: the
/// one placement measurement and drawing share. Empty cells fall back to a
/// font-size-derived height so blank lines still advance the baseline.
///
/// The envelope is the ink extent of every glyph, rule and underline
/// relative to the baseline, and the width the sum of the advances; the pen
/// advances the same way, gap before a script, then the glyph.
fn place_cell(
    sink: &mut dyn GlyphSink,
    segments: &[RichSegment],
    rt: &RichText,
    origin: (f32, f32),
    policy: FontPolicy,
) -> TextMetrics {
    // A cell with rules (a legend mark) paints its rules first, so a glyph
    // placed over a rule (a line's marker, #951) is drawn on top of it.
    if sink.paints() && segments.iter().any(|s| s.rule) {
        place_cell_pass(
            &mut PassSink {
                inner: sink,
                rules: true,
                in_rule: false,
            },
            segments,
            rt,
            origin,
            policy,
        );
        return place_cell_pass(
            &mut PassSink {
                inner: sink,
                rules: false,
                in_rule: false,
            },
            segments,
            rt,
            origin,
            policy,
        );
    }
    place_cell_pass(sink, segments, rt, origin, policy)
}

/// One painting pass of a cell with rules ([`place_cell`]): it hands the
/// inner sink only what is drawn for rules (`rules`), or only the rest.
struct PassSink<'a> {
    inner: &'a mut dyn GlyphSink,
    rules: bool,
    in_rule: bool,
}

impl PassSink<'_> {
    fn on(&self) -> bool {
        self.rules == self.in_rule
    }
}

impl GlyphSink for PassSink<'_> {
    fn paints(&self) -> bool {
        self.inner.paints()
    }
    fn rule_scope(&mut self, on: bool) {
        self.in_rule = on;
    }
    fn glyph(
        &mut self,
        font: FontRef<'static>,
        glyph: u16,
        size: f32,
        script: bool,
        pen: (f32, f32),
        color: &Color,
    ) {
        if self.on() {
            self.inner.glyph(font, glyph, size, script, pen, color);
        }
    }
    fn source_char(&mut self, ch: char) {
        if self.on() {
            self.inner.source_char(ch);
        }
    }
    fn glyph_ring(
        &mut self,
        font: FontRef<'static>,
        glyph: u16,
        size: f32,
        script: bool,
        pen: (f32, f32),
        color: &Color,
        reach: f32,
    ) {
        if self.on() {
            self.inner
                .glyph_ring(font, glyph, size, script, pen, color, reach);
        }
    }
    fn rect(&mut self, rect: RectF, color: &Color) {
        if self.on() {
            self.inner.rect(rect, color);
        }
    }
    fn polygon(&mut self, points: &[(f32, f32)], color: &Color) {
        if self.on() {
            self.inner.polygon(points, color);
        }
    }
    fn no_font(&mut self, role: crate::FontRole) {
        if !self.rules {
            self.inner.no_font(role);
        }
    }
}

/// [`place_cell`] through `sink`, painting what `sink` lets through.
fn place_cell_pass(
    sink: &mut dyn GlyphSink,
    segments: &[RichSegment],
    rt: &RichText,
    origin: (f32, f32),
    policy: FontPolicy,
) -> TextMetrics {
    let (mut pen_x, baseline) = origin;
    // The end and dash phase of the last rule drawn (#951): a rule that
    // starts where it ended, with the same dashes, continues its pattern,
    // so a line's two halves around its marker are one stroke.
    let mut rule_run: Option<(f32, f32, Option<&[f32]>)> = None;
    let mut total_w = 0.0f32;
    let mut max_ascent = 0.0f32;
    let mut max_descent = 0.0f32;
    // A cell whose math tree is malformed draws flat, as a consumer that
    // ignores math nodes would, identically in measure and draw. A cell
    // without a math face measures flat, and its draw fails with
    // `NoFont { role: Math }` (#525).
    let has_math = segments
        .iter()
        .any(|s| s.math_node.is_some() || s.math_parent.is_some())
        && crate::text::math::validate_math_segments(segments).is_ok();
    let math = has_math
        .then(|| math_font::MathFace::for_family(&rt.font))
        .flatten();
    if has_math && math.is_none() {
        sink.no_font(crate::FontRole::Math);
    }

    let mut i = 0;
    while i < segments.len() {
        let seg = &segments[i];
        i += 1;
        let drawn = DrawnChar::of(seg);
        let mut position = drawn.position;
        if let Some(face) = &math {
            if let Some(node) = seg.math_node {
                if matches!(node.kind, crate::text::MathKind::Math(_)) {
                    // A formula: one atom of the cell, laid out from the
                    // math face.
                    let end = crate::text::math::subtree_end(segments, i - 1);
                    let f = math_layout::place_formula(
                        sink,
                        rt,
                        segments,
                        (i - 1, end),
                        (pen_x, baseline),
                        policy,
                        face.clone(),
                    );
                    max_ascent = max_ascent.max(f.ascent);
                    max_descent = max_descent.max(f.descent);
                    total_w += f.width;
                    pen_x += f.width;
                    i = end;
                }
                // A text-mode `Scripts` node places nothing itself.
                continue;
            }
            // A text-mode script places its slots as the `superscript` and
            // `subscript` flags do, so the node and the flags give the same
            // pixels.
            // A Unicode script character in a slot combines with the
            // slot's position as it does with the flags (math segments
            // carry no flags).
            if let Some(parent) = seg.math_parent {
                position = match parent.slot {
                    1 => ScriptPosition::Superscript,
                    2 => ScriptPosition::Subscript,
                    _ => ScriptPosition::Base,
                }
                .with(drawn.position);
            }
        }
        let base = segment_base_size(seg, rt);
        let script = script_placement(position, base);
        let size = script.size;
        let y_offset = script.shift;
        let color = seg.color.unwrap_or(rt.color);
        let y = baseline + y_offset;

        // `advance` is the envelope's share of the width; `pen_advance` what
        // the pen moves after the script gap (identical sums, kept in the
        // order each was always added in).
        let (advance, pen_advance, seg_top, mut seg_bottom) = if seg.rule {
            // Drawn rule: a bar centered on the symbol axis. Width is the
            // fixed field; vertical extent is the bar thickness only.
            let field = seg.field_em.unwrap_or(1.0) * base;
            let thickness = seg
                .rule_thickness_em
                .unwrap_or(crate::text::RULE_THICKNESS_EM);
            let t = (base * thickness).max(1.0);
            let center = y_offset - base * RULE_Y_RATIO;
            let dash = seg.rule_dash.as_deref();
            let phase = match rule_run {
                Some((end, phase, run_dash)) if (end - pen_x).abs() < 0.01 && run_dash == dash => {
                    phase
                }
                _ => 0.0,
            };
            rule_run = Some((pen_x + field, phase + field, dash));
            if sink.paints() {
                sink.rule_scope(true);
                place_rule(sink, seg, (pen_x, y), field, t, base, &color, phase);
                sink.rule_scope(false);
            }
            (field, field, center - t * 0.5, center + t * 0.5)
        } else {
            let ch = seg.char_set.glyph_char(drawn.text);
            // A math character draws from the math face (whatever the
            // policy), falling back to the text chain when the face lacks it.
            let resolved = (seg.char_set == crate::text::CharSet::Math)
                .then(|| math_layout::math_text_glyph(rt, seg, ch))
                .flatten()
                .or_else(|| {
                    let font = glyph_font(policy, &rt.font, seg.bold, seg.italic, ch)?;
                    Some((font, font.charmap().map(ch)))
                });
            if resolved.is_none() {
                sink.no_font(policy.role());
            }
            // A glyph at a script position is not hinted when painted
            // (#357); the extents are unhinted either way.
            let at_script = position != ScriptPosition::Base;
            let g = resolved.map_or(GlyphExtents::EMPTY, |(font, glyph)| {
                glyph_extents_id(font, size, glyph)
            });
            let has_ink = g.ink_right > g.ink_left && g.ink_bottom > g.ink_top;
            // A swatch wider than its square (#924) or of a height of its
            // own (#1054; a square that high unless it has a width too) and
            // a ring around the glyph (#921) grow the field and the ink.
            let wide = seg
                .swatch_width_em
                .or(seg.swatch_height_em)
                .filter(|_| seg.field_em.is_some());
            // The mark's top and bottom from the baseline: the glyph's ink,
            // or a swatch height centred on the middle of the capitals
            // (the ink's middle when the face names no capital height).
            let (mark_top, mark_bottom) = match seg.swatch_height_em.filter(|_| wide.is_some()) {
                Some(h) => {
                    let cap =
                        resolved.map_or(0.0, |(font, _)| font.metrics(&[]).scale(size).cap_height);
                    let middle = if cap > 0.0 {
                        -cap * 0.5
                    } else {
                        (g.ink_top + g.ink_bottom) * 0.5
                    };
                    (middle - h * base * 0.5, middle + h * base * 0.5)
                }
                None => (g.ink_top, g.ink_bottom),
            };
            let ring = seg
                .swatch_outline
                .as_ref()
                .filter(|_| wide.is_none() && ch != SWATCH_SQUARE)
                .map(|outline| (outline.color, swatch_ring_reach(outline, base)));
            let field_advance = seg
                .field_em
                .map(|f| f * base)
                .map(|field| wide.map_or(field, |w| field.max(w * base)));
            let pen_advance = match field_advance {
                Some(field) => {
                    // Center the glyph ink (or the wide swatch) inside the
                    // fixed field.
                    let inset = (field - g.advance) * 0.5;
                    let mark = match wide {
                        Some(w) => RectF {
                            x: pen_x + (field - w * base) * 0.5,
                            y: y + mark_top,
                            width: w * base,
                            height: mark_bottom - mark_top,
                        },
                        None => RectF {
                            x: pen_x + inset + g.ink_left,
                            y: y + g.ink_top,
                            width: g.ink_right - g.ink_left,
                            height: g.ink_bottom - g.ink_top,
                        },
                    };
                    if let Some(ground) = &seg.swatch_ground
                        && wide.is_none()
                        && sink.paints()
                        && has_ink
                    {
                        place_swatch_ground(sink, mark, ch, ground);
                    }
                    match (wide, resolved) {
                        (Some(_), _) => {
                            if has_ink {
                                sink.rect(mark, &color);
                            }
                        }
                        (None, Some((font, glyph))) => {
                            if let Some((ring_color, reach)) = &ring {
                                sink.glyph_ring(
                                    font,
                                    glyph,
                                    size,
                                    at_script,
                                    (pen_x + inset, y),
                                    ring_color,
                                    *reach,
                                );
                            }
                            sink.source_char(ch);
                            sink.glyph(font, glyph, size, at_script, (pen_x + inset, y), &color);
                        }
                        (None, None) => {}
                    }
                    if let Some(pattern) = &seg.swatch_pattern
                        && sink.paints()
                        && has_ink
                    {
                        place_swatch_pattern(sink, mark, pattern, &color, SWATCH_PATTERN_PERIODS);
                    }
                    if let Some(outline) = &seg.swatch_outline
                        && ring.is_none()
                        && sink.paints()
                        && has_ink
                    {
                        place_swatch_outline(sink, mark, outline, base);
                    }
                    field
                }
                None => {
                    pen_x += script.kern_before;
                    if let Some((font, glyph)) = resolved {
                        sink.source_char(ch);
                        sink.glyph(font, glyph, size, at_script, (pen_x, y), &color);
                    }
                    g.advance
                }
            };
            // A fixed field replaces both the kern and the glyph advance.
            let adv = match field_advance {
                Some(field) => field,
                None => script.advance(g.advance),
            };
            let reach = ring.map_or(0.0, |(_, reach)| reach);
            (
                adv,
                pen_advance,
                y_offset + mark_top - reach,
                y_offset + mark_bottom + reach,
            )
        };

        if seg.underline {
            let underline_top = y_offset + size * UNDERLINE_Y_OFFSET_RATIO;
            let underline_thickness = (size * UNDERLINE_THICKNESS_RATIO).max(1.0);
            seg_bottom = seg_bottom.max(underline_top + underline_thickness);
            sink.rect(
                RectF {
                    x: pen_x,
                    y: y + size * UNDERLINE_Y_OFFSET_RATIO,
                    width: pen_advance,
                    height: underline_thickness,
                },
                &color,
            );
        }

        max_ascent = max_ascent.max(-seg_top);
        max_descent = max_descent.max(seg_bottom);
        total_w += advance;
        pen_x += pen_advance;
    }

    if segments.is_empty() || (max_ascent == 0.0 && max_descent == 0.0) {
        // Blank line: keep vertical rhythm from the nominal font size.
        max_ascent = rt.font_size * 0.75;
        max_descent = rt.font_size * 0.25;
    }
    TextMetrics {
        width: total_w,
        ascent: max_ascent,
        descent: max_descent,
    }
}

/// The filled square, the glyph of a swatch: its outline is drawn inside
/// it (#825); any other glyph's is a ring around it (#921).
const SWATCH_SQUARE: char = '\u{25A0}';

/// How far the ring of a legend mark (#921) reaches past its glyph's edge:
/// the outline's width at the base font size `base`, at least one render
/// pixel.
fn swatch_ring_reach(outline: &model::SwatchOutline, base: f32) -> f32 {
    (outline.width_em * base).max(1.0)
}

/// The points of a circle's ground, inscribed in its glyph's box.
const GROUND_CIRCLE_POINTS: usize = 32;

/// How much of an open glyph's box its ground covers (#921), about the
/// box's centre: the ground stays under the glyph's stroke, so its
/// antialiased edge never shows outside it.
const GROUND_SHARE: f32 = 0.9;

/// The ground of an open marker glyph `ch` (#921): the glyph's inside as a
/// convex polygon in its ink box `ink`, filled in `ground` under the glyph.
/// A glyph without an inside (`× + |`, the letters) draws none.
fn place_swatch_ground(sink: &mut dyn GlyphSink, ink: RectF, ch: char, ground: &Color) {
    let (cx, cy) = (ink.x + ink.width * 0.5, ink.y + ink.height * 0.5);
    let (hw, hh) = (
        ink.width * 0.5 * GROUND_SHARE,
        ink.height * 0.5 * GROUND_SHARE,
    );
    let (l, r, t, b) = (cx - hw, cx + hw, cy - hh, cy + hh);
    match ch {
        '\u{25CB}' => {
            let mut points = [(0.0, 0.0); GROUND_CIRCLE_POINTS];
            for (i, p) in points.iter_mut().enumerate() {
                let a = i as f32 * std::f32::consts::TAU / GROUND_CIRCLE_POINTS as f32;
                *p = (cx + hw * a.cos(), cy + hh * a.sin());
            }
            sink.polygon(&points, ground);
        }
        '\u{25A1}' => sink.polygon(&[(l, t), (r, t), (r, b), (l, b)], ground),
        '\u{25B3}' => sink.polygon(&[(cx, t), (r, b), (l, b)], ground),
        '\u{25BD}' => sink.polygon(&[(l, t), (r, t), (cx, b)], ground),
        '\u{25C1}' => sink.polygon(&[(l, cy), (r, t), (r, b)], ground),
        '\u{25B7}' => sink.polygon(&[(l, t), (r, cy), (l, b)], ground),
        '\u{25CA}' => sink.polygon(&[(cx, t), (r, cy), (cx, b), (l, cy)], ground),
        _ => {}
    }
}

/// The outline of a legend swatch (#825): four rectangles inside the
/// swatch glyph's ink box `ink`, `outline.width_em` of the base font size
/// `base` wide (at least one render pixel, at most half the box), in the
/// outline's colour, so the mark is drawn where the glyph is and the box
/// the layout measured does not grow.
fn place_swatch_outline(
    sink: &mut dyn GlyphSink,
    ink: RectF,
    outline: &model::SwatchOutline,
    base: f32,
) {
    let half = ink.width.min(ink.height) * 0.5;
    let w = (outline.width_em * base).max(1.0).min(half);
    if !(w > 0.0) {
        return;
    }
    let color = &outline.color;
    let (x0, y0, x1, y1) = (ink.x, ink.y, ink.x + ink.width, ink.y + ink.height);
    sink.rect(
        RectF {
            x: x0,
            y: y0,
            width: ink.width,
            height: w,
        },
        color,
    );
    sink.rect(
        RectF {
            x: x0,
            y: y1 - w,
            width: ink.width,
            height: w,
        },
        color,
    );
    sink.rect(
        RectF {
            x: x0,
            y: y0 + w,
            width: w,
            height: ink.height - 2.0 * w,
        },
        color,
    );
    sink.rect(
        RectF {
            x: x1 - w,
            y: y0 + w,
            width: w,
            height: ink.height - 2.0 * w,
        },
        color,
    );
}

/// The periods of a fill pattern across a legend swatch (#790): the swatch
/// is a key a few pixels wide, so its pattern is scaled to fit this many
/// lines across, keeping the pattern's kind, colour and its line width's
/// share of the spacing.
const SWATCH_PATTERN_PERIODS: f32 = 3.0;

/// The fill pattern of a patterned series' legend swatch (#790), drawn as
/// geometry over the swatch glyph's ink box `ink`: rectangles for straight
/// lines, the diagonal bands cut to the box, and octagons for dots, in the
/// pattern's ink over `base` ([`crate::data_render::fill_pattern_ink`]).
/// Lines follow `fill_pattern.wgsl`: `Diagonal` runs along `x - y` constant
/// and `AntiDiagonal` along `x + y` constant.
///
/// `periods` is how many periods the box's shorter side holds:
/// [`SWATCH_PATTERN_PERIODS`] on a swatch, 1 on a line fill's band, which
/// is a few pixels tall (#901).
fn place_swatch_pattern(
    sink: &mut dyn GlyphSink,
    ink: RectF,
    pattern: &model::FillPattern,
    base: &Color,
    periods: f32,
) {
    use model::FillPatternKind as K;
    let color = crate::data_render::fill_pattern_ink(pattern, *base);
    let s = ink.width.min(ink.height) / periods;
    if !(s > 0.0) || !pattern.is_valid() {
        return;
    }
    // At least one render pixel wide, so the key shows at 1x.
    let w = (s * pattern.line_width / pattern.spacing).max(1.0).min(s);
    let (x0, y0, x1, y1) = (ink.x, ink.y, ink.x + ink.width, ink.y + ink.height);
    let cx = ink.x + ink.width * 0.5;
    let cy = ink.y + ink.height * 0.5;
    // Straight lines, centred on the box's middle line.
    let lines = |sink: &mut dyn GlyphSink, vertical: bool| {
        let (lo, hi, mid) = if vertical { (x0, x1, cx) } else { (y0, y1, cy) };
        let first = ((lo - mid) / s).floor() as i32;
        let last = ((hi - mid) / s).ceil() as i32;
        for k in first..=last {
            let c = mid + k as f32 * s;
            let (a, b) = ((c - w * 0.5).max(lo), (c + w * 0.5).min(hi));
            if b > a {
                let q = if vertical {
                    [(a, y0), (b, y0), (b, y1), (a, y1)]
                } else {
                    [(x0, a), (x1, a), (x1, b), (x0, b)]
                };
                sink.polygon(&q, &color);
            }
        }
    };
    // Diagonal bands: `n · p` within `w / 2` of `k s`, cut to the box.
    let bands = |sink: &mut dyn GlyphSink, n: (f32, f32)| {
        let at = |p: (f32, f32)| n.0 * (p.0 - cx) + n.1 * (p.1 - cy);
        let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
        let reach = corners.iter().map(|&p| at(p).abs()).fold(0.0f32, f32::max);
        let count = (reach / s).ceil() as i32;
        for k in -count..=count {
            let c = k as f32 * s;
            let mut poly = ClippedPolygon::from(corners);
            poly.clip(|p| at(p) - (c - w * 0.5));
            poly.clip(|p| (c + w * 0.5) - at(p));
            if poly.len >= 3 {
                sink.polygon(&poly.points[..poly.len], &color);
            }
        }
    };
    const H: f32 = std::f32::consts::FRAC_1_SQRT_2;
    match pattern.kind {
        K::Vertical => lines(sink, true),
        K::Horizontal => lines(sink, false),
        K::Cross => {
            lines(sink, true);
            lines(sink, false);
        }
        K::Diagonal => bands(sink, (H, -H)),
        K::AntiDiagonal => bands(sink, (H, H)),
        K::DiagonalCross => {
            bands(sink, (H, -H));
            bands(sink, (H, H));
        }
        K::Dots => {
            // A dot as wide as 0.7 of a period at least: a key's dots of the
            // pattern's share would be a pixel speck.
            let r = w.max(s * 0.7) * 0.5;
            // `periods` dots across the shorter side, and as many more
            // along the longer one as fit in its extra length.
            let half = (periods * 0.5).floor() as i32;
            let extra = |side: f32| ((side - ink.width.min(ink.height)) / (2.0 * s)).floor() as i32;
            let half_x = half + extra(ink.width);
            let half_y = half + extra(ink.height);
            for j in -half_y..=half_y {
                for i in -half_x..=half_x {
                    let (px, py) = (cx + i as f32 * s, cy + j as f32 * s);
                    if px - r < x0 || px + r > x1 || py - r < y0 || py + r > y1 {
                        continue;
                    }
                    let mut q = [(0.0, 0.0); 8];
                    for (m, v) in q.iter_mut().enumerate() {
                        let t = (m as f32 + 0.5) * std::f32::consts::FRAC_PI_4;
                        *v = (px + r * t.cos(), py + r * t.sin());
                    }
                    sink.polygon(&q, &color);
                }
            }
        }
        // #551: a kind this renderer does not know draws no pattern.
        _ => {}
    }
}

/// A convex polygon of at most eight corners cut by half-planes
/// (Sutherland–Hodgman): a rectangle cut by the two sides of a band has at
/// most six. Fixed size, no allocation.
struct ClippedPolygon {
    points: [(f32, f32); 8],
    len: usize,
}

impl From<[(f32, f32); 4]> for ClippedPolygon {
    fn from(corners: [(f32, f32); 4]) -> Self {
        let mut points = [(0.0, 0.0); 8];
        points[..4].copy_from_slice(&corners);
        Self { points, len: 4 }
    }
}

impl ClippedPolygon {
    /// Keep the part where `side(p) >= 0` (`side` linear in `p`).
    fn clip(&mut self, side: impl Fn((f32, f32)) -> f32) {
        let mut out = [(0.0, 0.0); 8];
        let mut n = 0;
        for i in 0..self.len {
            let a = self.points[i];
            let b = self.points[(i + 1) % self.len];
            let (sa, sb) = (side(a), side(b));
            if sa >= 0.0 && n < out.len() {
                out[n] = a;
                n += 1;
            }
            if (sa >= 0.0) != (sb >= 0.0) && n < out.len() {
                let t = sa / (sa - sb);
                out[n] = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                n += 1;
            }
        }
        self.points = out;
        self.len = n;
    }
}

/// A rule segment filling its fixed `field` with its pen at `pen`
/// (left, baseline): the band under it, then the solid or dashed bar of
/// thickness `t`, centered on the symbol axis — the exact-length line stroke
/// of legend marks.
///
/// A dashed rule starts its pattern `phase` pixels in: where the rule
/// before it ended, when it continues that rule (#951).
#[allow(clippy::too_many_arguments)]
fn place_rule(
    sink: &mut dyn GlyphSink,
    seg: &RichSegment,
    pen: (f32, f32),
    field: f32,
    t: f32,
    base: f32,
    color: &Color,
    phase: f32,
) {
    let (pen_x, y) = pen;
    let ry = y - base * RULE_Y_RATIO - t * 0.5;
    // The band goes under the rule first, so a dashed rule's gaps show the
    // band and a solid rule covers its top edge.
    if let Some(band) = &seg.rule_band {
        let top = y - base * RULE_Y_RATIO;
        let bottom = y - base * RULE_BAND_BOTTOM_RATIO;
        let rect = RectF {
            x: pen_x,
            y: top,
            width: field,
            height: (bottom - top).max(1.0),
        };
        sink.rect(rect, band);
        // A patterned line fill's pattern over its band (#901), as a
        // patterned swatch's over its square.
        if let Some(pattern) = &seg.swatch_pattern
            && sink.paints()
        {
            place_swatch_pattern(sink, rect, pattern, band, 1.0);
        }
    }
    let bar = RectF {
        x: pen_x,
        y: ry,
        width: field,
        height: t,
    };
    match &seg.rule_dash {
        Some(pattern) => place_dashed_rule(sink, bar, color, pattern, base, phase),
        None => sink.rect(bar, color),
    }
}

fn place_dashed_rule(
    sink: &mut dyn GlyphSink,
    rect: RectF,
    color: &Color,
    dash_em: &[f32],
    base: f32,
    phase: f32,
) {
    let pattern: Vec<f32> = dash_em
        .iter()
        .filter_map(|v| {
            let px = *v * base;
            (px.is_finite() && px > 0.0).then_some(px)
        })
        .collect();
    if pattern.is_empty() {
        sink.rect(rect, color);
        return;
    }

    // Skip `phase` pixels of the pattern: whole dashes and gaps, then the
    // part of the one it falls in. An odd pattern repeats with ink and gap
    // swapped, so its period is twice its sum.
    let sum: f32 = pattern.iter().sum();
    let period = if pattern.len() % 2 == 1 {
        2.0 * sum
    } else {
        sum
    };
    let mut skip = if phase.is_finite() && period > 0.0 {
        phase.rem_euclid(period)
    } else {
        0.0
    };
    let mut pattern_i = 0usize;
    let mut ink = true;
    while skip >= pattern[pattern_i % pattern.len()] {
        skip -= pattern[pattern_i % pattern.len()];
        pattern_i += 1;
        ink = !ink;
    }

    let mut offset = 0.0;
    while offset < rect.width {
        let len = (pattern[pattern_i % pattern.len()] - skip).min(rect.width - offset);
        skip = 0.0;
        if ink {
            sink.rect(
                RectF {
                    x: rect.x + offset,
                    y: rect.y,
                    width: len,
                    height: rect.height,
                },
                color,
            );
        }
        offset += len;
        pattern_i += 1;
        ink = !ink;
    }
}

#[cfg(test)]
mod dashed_rule_tests {
    use super::*;

    /// Records the rectangles it is handed, and the glyphs as markers in
    /// the order they arrive.
    #[derive(Default)]
    struct Drawn {
        rects: Vec<RectF>,
        order: Vec<char>,
    }

    impl GlyphSink for Drawn {
        fn paints(&self) -> bool {
            true
        }
        fn glyph(
            &mut self,
            _: FontRef<'static>,
            _: u16,
            _: f32,
            _: bool,
            _: (f32, f32),
            _: &Color,
        ) {
            self.order.push('g');
        }
        fn rect(&mut self, r: RectF, _: &Color) {
            self.rects.push(r);
            self.order.push('r');
        }
        fn polygon(&mut self, _: &[(f32, f32)], _: &Color) {}
        fn no_font(&mut self, _: crate::FontRole) {}
    }

    /// #951: a line's two halves around its marker (a rule, a glyph in a
    /// field of no width, a rule) draw the same dashes as one rule of the
    /// whole width, and the marker over both.
    #[test]
    fn a_lines_halves_continue_one_dash_pattern_under_the_marker() {
        let blue = Color::rgb(0.0, 0.0, 1.0);
        let dash = vec![0.5, 0.3];
        let text = |segments: Vec<RichSegment>| RichText::new(segments, Color::BLACK, 20.0, "");
        let draw = |rt: &RichText| {
            let mut sink = Drawn::default();
            place_rich_text(&mut sink, rt, (10.0, 40.0), FontPolicy::Standard);
            sink
        };
        let whole = draw(&text(vec![RichSegment::dashed_rule(
            2.0,
            Some(blue),
            dash.clone(),
        )]));
        let halves = draw(&text(vec![
            RichSegment::dashed_rule(1.0, Some(blue), dash.clone()),
            RichSegment::fielded('\u{25CF}', 0.0, Some(blue)),
            RichSegment::dashed_rule(1.0, Some(blue), dash),
        ]));
        // Merge touching dashes: the halves split a dash at the middle.
        let spans = |rects: &[RectF]| {
            let mut out: Vec<(f32, f32)> = Vec::new();
            for r in rects {
                match out.last_mut() {
                    Some(last) if (last.1 - r.x).abs() < 1e-3 => last.1 = r.x + r.width,
                    _ => out.push((r.x, r.x + r.width)),
                }
            }
            out
        };
        let (a, b) = (spans(&whole.rects), spans(&halves.rects));
        assert_eq!(a.len(), b.len(), "{a:?} vs {b:?}");
        for (x, y) in a.iter().zip(&b) {
            assert!(
                (x.0 - y.0).abs() < 1e-3 && (x.1 - y.1).abs() < 1e-3,
                "{a:?} vs {b:?}"
            );
        }
        // Every rule rectangle is drawn before the marker.
        let glyph_at = halves.order.iter().position(|c| *c == 'g').unwrap();
        assert!(
            halves.order[glyph_at..].iter().all(|c| *c == 'g'),
            "{:?}",
            halves.order
        );
    }

    /// The mask cache stays inside its byte budget however many sizes a
    /// thread rasterizes, and the metrics cache inside its entry cap (#152).
    #[test]
    fn glyph_caches_stay_bounded() {
        let font = glyph_font(FontPolicy::Standard, "", false, false, 'M').unwrap();
        let glyph = font.charmap().map('M');
        let mut cleared = false;
        let mut previous = 0usize;
        for step in 0..12u16 {
            let size = 4000.0 + f32::from(step);
            with_glyph_mask_id(font, size, glyph, 0, true, |_| {}).unwrap();
            let bytes = MASK_CACHE.with(|cache| cache.borrow().bytes);
            assert!(
                bytes <= MASK_CACHE_BUDGET_BYTES,
                "{bytes} mask bytes cached"
            );
            cleared |= bytes < previous;
            previous = bytes;
        }
        assert!(
            cleared,
            "twelve 4000 px masks pass the budget and clear the cache"
        );

        for step in 0..(METRICS_CACHE_MAX_ENTRIES as u32 + 10) {
            glyph_extents_id(font, 8.0 + step as f32 * 0.001, glyph);
            let entries = METRICS_CACHE.with(|cache| cache.borrow().len());
            assert!(entries <= METRICS_CACHE_MAX_ENTRIES);
        }
    }

    /// A stroked glyph (#357) is its own mask, reaching half the stroke past
    /// the fill on every side, and the plain fill is unchanged by it.
    #[test]
    fn a_stroked_glyph_has_its_own_wider_mask() {
        let font = glyph_font(FontPolicy::Standard, "", false, false, 'o').unwrap();
        let glyph = font.charmap().map('o');
        let size_of = |stroke: f32| {
            let mut out = (0i32, 0i32, 0u32, 0u32);
            with_glyph_mask_stroked(font, 24.0, glyph, 0, false, stroke, |m| {
                out = (m.left, m.top, m.width, m.height);
            })
            .unwrap();
            out
        };
        let plain = size_of(0.0);
        let stroked = size_of(4.0);
        assert_eq!(size_of(0.0), plain, "the fill keeps its mask");
        assert!(
            stroked.2 >= plain.2 + 3 && stroked.3 >= plain.3 + 3,
            "{plain:?} -> {stroked:?}"
        );
        assert!(
            stroked.0 < plain.0 && stroked.1 > plain.1,
            "{plain:?} -> {stroked:?}"
        );
    }

    /// A glyph above `MAX_GLYPH_PX` is an error, not a mask of gigabytes,
    /// and the error reaches the caller of the draw (#152).
    #[test]
    fn a_glyph_above_the_size_limit_is_an_error() {
        let font = glyph_font(FontPolicy::Standard, "", false, false, 'x').unwrap();
        let glyph = font.charmap().map('x');
        assert!(with_glyph_mask_id(font, MAX_GLYPH_PX, glyph, 0, false, |_| {}).is_ok());
        for size in [MAX_GLYPH_PX + 1.0, 50_000.0, f32::INFINITY, f32::NAN] {
            assert!(matches!(
                with_glyph_mask_id(font, size, glyph, 0, false, |_| {}),
                Err(crate::FiggyError::InvalidConfig {
                    field: "font size",
                    ..
                })
            ));
        }
        let mut canvas = Canvas::new(16, 16).unwrap();
        let rt = RichText::plain("x", Color::BLACK, 50_000.0, "");
        assert!(draw_rich_text(&mut canvas, &rt, (0.0, 8.0), FontPolicy::Standard).is_err());
        assert!(
            draw_plain_text(
                &mut canvas,
                "x",
                (0.0, 8.0),
                Color::BLACK,
                "",
                50_000.0,
                false,
                false,
                FontPolicy::Standard,
            )
            .is_err()
        );
    }

    /// Every bundled font file is a single face at offset 0, which
    /// `bundled_face` relies on to skip the fallible parse.
    #[test]
    fn bundled_fonts_are_single_faces() {
        for bytes in [
            HANDWRITTEN_REGULAR,
            HANDWRITTEN_BOLD,
            HANDWRITTEN_ITALIC,
            HANDWRITTEN_BOLD_ITALIC,
            embedded_bytes(false, false),
            embedded_bytes(true, false),
            embedded_bytes(false, true),
            embedded_bytes(true, true),
        ] {
            let parsed = FontRef::from_index(bytes, 0).expect("bundled font parses");
            assert_eq!(parsed.offset, 0);
        }
        assert!(math_font::MathFace::for_family("").is_some());
    }

    /// #527: with `font-dashboard`, each Figgy Dashboard Sans family name
    /// resolves through the family lookup to its bundled face, a single face
    /// at offset 0; the Regular family's bold segment takes the Bold face, a
    /// one-face family keeps its face for bold, and an italic segment takes
    /// the upright face (the font has no italic).
    #[cfg(feature = "font-dashboard")]
    #[test]
    fn dashboard_faces_resolve_by_family_name() {
        for (family, bold, bytes) in [
            (DASHBOARD_FAMILY, false, DASHBOARD_REGULAR),
            (DASHBOARD_FAMILY, true, DASHBOARD_BOLD),
            (DASHBOARD_MEDIUM_FAMILY, false, DASHBOARD_MEDIUM),
            (DASHBOARD_MEDIUM_FAMILY, true, DASHBOARD_MEDIUM),
            (DASHBOARD_SEMIBOLD_FAMILY, false, DASHBOARD_SEMIBOLD),
            (DASHBOARD_SEMIBOLD_FAMILY, true, DASHBOARD_SEMIBOLD),
        ] {
            let parsed = FontRef::from_index(bytes, 0).expect("bundled font parses");
            assert_eq!(parsed.offset, 0);
            for italic in [false, true] {
                let face = resolve_font(family, bold, italic).expect("a face");
                assert!(
                    std::ptr::eq(face.data, bytes),
                    "{family} bold={bold} italic={italic}"
                );
            }
            assert!(font_family_available(family));
        }
        assert!(dashboard_font("figgy dashboard sans", false).is_none());
    }

    // The band of a filled line's legend mark is painted under the rule in
    // the band colour, inside the rule's fixed field, and leaves the measured
    // width and height of the mark unchanged.
    #[test]
    fn rule_band_fills_under_the_rule_without_changing_the_symbol_metrics() {
        let band = Color::new(0.0, 0.0, 1.0, 1.0);
        let make = |band: Option<Color>| {
            RichText::new(
                vec![
                    RichSegment::rule(2.0, Some(Color::new(1.0, 0.0, 0.0, 1.0)))
                        .with_rule_band(band),
                ],
                Color::BLACK,
                16.0,
                String::new(),
            )
        };
        let plain = make(None);
        let banded = make(Some(band));
        assert_eq!(
            measure_rich_text(&plain, FontPolicy::Standard),
            measure_rich_text(&banded, FontPolicy::Standard)
        );

        let mut canvas = Canvas::new(48, 32).unwrap();
        draw_rich_text(&mut canvas, &banded, (4.0, 24.0), FontPolicy::Standard).unwrap();
        let rgba = canvas.into_rgba();
        let px =
            |x: u32, y: u32| &rgba[((y * 48 + x) * 4) as usize..((y * 48 + x) * 4 + 4) as usize];
        // Rule center: 0.3 em above the baseline, i.e. y ≈ 24 − 4.8.
        let rule = px(20, 19);
        assert!(rule[0] > 200 && rule[2] < 60, "rule row is red: {rule:?}");
        // Halfway between the rule and the baseline: the band.
        let in_band = px(20, 22);
        assert!(
            in_band[2] > 200 && in_band[0] < 60,
            "band row is blue: {in_band:?}"
        );
        // Below the baseline and outside the field: nothing.
        assert_eq!(px(20, 26)[3], 0);
        assert_eq!(px(40, 22)[3], 0);
        let mut plain_canvas = Canvas::new(48, 32).unwrap();
        draw_rich_text(&mut plain_canvas, &plain, (4.0, 24.0), FontPolicy::Standard).unwrap();
        assert_eq!(
            plain_canvas.into_rgba()[((22 * 48 + 20) * 4 + 3) as usize],
            0
        );
    }

    // A rule draws as thick as its stored `rule_thickness_em`; a rule that
    // stores none keeps the thickness every rule had before the field.
    #[test]
    fn rule_thickness_follows_the_stored_em_and_defaults_to_the_legacy_bar() {
        let make = |thickness: Option<f32>| {
            RichText::new(
                vec![RichSegment::rule(2.0, Some(Color::BLACK)).with_rule_thickness(thickness)],
                Color::BLACK,
                20.0,
                String::new(),
            )
        };
        let inked_rows = |rt: &RichText| {
            let mut canvas = Canvas::new(48, 40).unwrap();
            draw_rich_text(&mut canvas, rt, (4.0, 30.0), FontPolicy::Standard).unwrap();
            let rgba = canvas.into_rgba();
            // Rows whose middle column is mostly covered.
            (0..40u32)
                .filter(|&y| rgba[((y * 48 + 24) * 4 + 3) as usize] > 127)
                .count()
        };
        let legacy = inked_rows(&make(None));
        // 0.09 em × 20 px = 1.8 px.
        assert!((1..=2).contains(&legacy), "legacy bar rows: {legacy}");
        assert_eq!(
            legacy,
            inked_rows(&make(Some(crate::text::RULE_THICKNESS_EM)))
        );
        // 0.3 em × 20 px = 6 px.
        let thick = inked_rows(&make(Some(0.3)));
        assert!((5..=7).contains(&thick), "0.3 em bar rows: {thick}");
        // The measured height grows with the bar.
        let thin_m = measure_rich_text(&make(None), FontPolicy::Standard);
        let thick_m = measure_rich_text(&make(Some(0.3)), FontPolicy::Standard);
        assert!(thick_m.ascent + thick_m.descent > thin_m.ascent + thin_m.descent);
        assert_eq!(thin_m.width, thick_m.width);
    }

    #[test]
    fn dashed_rule_renders_visible_gaps_inside_fixed_field() {
        let rt = RichText::new(
            vec![RichSegment::dashed_rule(
                2.0,
                Some(Color::BLACK),
                vec![0.25, 0.25],
            )],
            Color::BLACK,
            16.0,
            String::new(),
        );
        let mut canvas = Canvas::new(48, 32).unwrap();
        draw_rich_text(&mut canvas, &rt, (4.0, 20.0), FontPolicy::Standard).unwrap();
        let rgba = canvas.into_rgba();
        let ink_cols: Vec<u32> = (0..48u32)
            .filter(|&x| (0..32u32).any(|y| rgba[((y * 48 + x) * 4 + 3) as usize] > 0))
            .collect();
        let first = *ink_cols.first().unwrap();
        let last = *ink_cols.last().unwrap();
        let gap =
            (first..=last).any(|x| !(0..32u32).any(|y| rgba[((y * 48 + x) * 4 + 3) as usize] > 0));
        assert!(
            gap,
            "dashed legend rule should leave at least one transparent gap"
        );
    }
}

// Public rendering API.

/// Draw `rt` at `origin` (left edge of the block, baseline **of the first
/// line**). The caller is responsible for measuring and placing the block —
/// this function does not position it. `'\n'` segments start a new line;
/// subsequent baselines advance by the previous line's descent + the next
/// line's ascent. Inside the block, which is as wide as its widest line, each
/// line is offset by `rt.align` ([`TextAlign::line_offset`]); its tab-column
/// cells move with it.
///
/// [`TextAlign::line_offset`]: crate::text::TextAlign::line_offset
///
/// A glyph above `MAX_GLYPH_PX` is an error; the glyphs before it are drawn.
#[cfg(any(test, feature = "test-internals"))]
pub fn draw_rich_text(
    canvas: &mut Canvas,
    rt: &RichText,
    origin: (f32, f32),
    policy: FontPolicy,
) -> crate::Result<()> {
    draw_rich_text_at(canvas, rt, origin, policy, 1.0)
}

/// [`draw_rich_text`] for a text whose sizes carry `pixel_scale` pixels
/// per logical pixel (a display or export scale): its glyphs are hinted
/// only at 1x, so every other scale draws the 1x layout unhinted (#357,
/// [`glyph_hinting`]).
pub(crate) fn draw_rich_text_at(
    canvas: &mut Canvas,
    rt: &RichText,
    origin: (f32, f32),
    policy: FontPolicy,
    pixel_scale: f32,
) -> crate::Result<()> {
    let mut sink = CanvasSink::at(canvas, pixel_scale);
    place_rich_text(&mut sink, rt, origin, policy);
    sink.finish()
}

/// The placement of [`draw_rich_text`]: every glyph and rule of `rt` at
/// `origin` (left edge of the block, baseline of the first line) handed to
/// `sink`. The canvas paints through it and the vector export writes from
/// it, so both place the same glyphs at the same pens.
pub(crate) fn place_rich_text(
    sink: &mut dyn GlyphSink,
    rt: &RichText,
    origin: (f32, f32),
    policy: FontPolicy,
) {
    let doc = layout_doc(rt, policy);
    let (x, mut baseline) = origin;
    let block_width = block_width(&doc.line_metrics);

    for (i, cells) in doc.line_cells.iter().enumerate() {
        if i > 0 {
            baseline += line_advance(&doc.line_metrics[i - 1], &doc.line_metrics[i], rt);
        }
        let line_x = x + rt.align.line_offset(block_width, doc.line_metrics[i].width);
        for (k, cell) in cells.iter().enumerate() {
            place_cell(
                sink,
                cell,
                rt,
                (line_x + doc.col_starts[k], baseline),
                policy,
            );
        }
    }
}

/// Measurement result returned by [`measure_rich_text`].
///
/// - `width`: widest line's total advance.
/// - `ascent`: first line's rise above its baseline (positive).
/// - `descent`: everything below the first baseline (positive) — includes
///   super/sub y-offsets, underline bars, and **all subsequent lines** when
///   the text contains `'\n'` segments.
///
/// `height() = ascent + descent` is the full vertical envelope, so block
/// centering math works unchanged for multi-line text.
pub use crate::text::TextExtents as TextMetrics;

/// CPU-raster implementation of the model crate's [`crate::MeasureText`] contract.
///
/// Inject this wherever the model needs glyph extents — element bounds for
/// `Selectable::selection_box`, hit tests, etc. — so model-side geometry uses
/// the same measurements the renderer draws with. Build it with
/// [`CpuTextMeasure::for_style`] so sketch-mode charts measure with the same
/// handwritten face they draw with; `default()` measures the standard face.
#[derive(Clone, Copy, Default)]
pub struct CpuTextMeasure {
    policy: FontPolicy,
}

impl CpuTextMeasure {
    /// Measure with the font the given draw style actually renders.
    pub fn for_style(style: &crate::config::DrawStyle) -> Self {
        Self {
            policy: FontPolicy::for_style(style),
        }
    }

    /// Measure with an explicit font policy.
    pub(crate) fn with_policy(policy: FontPolicy) -> Self {
        Self { policy }
    }
}

impl crate::text::MeasureText for CpuTextMeasure {
    fn measure_rich(&self, rt: &RichText) -> crate::text::TextExtents {
        measure_rich_text(rt, self.policy)
    }

    /// Every glyph's ink box and every rule of `rt` at `origin`, from the
    /// placement the raster and the vector export draw (#357).
    fn ink_boxes(&self, rt: &RichText, origin: (f32, f32), each: &mut dyn FnMut(RectF)) {
        place_rich_text(&mut InkSink(each), rt, origin, self.policy);
    }

    /// A tick label's extents as the raster draws plain text: per glyph,
    /// in this measure's font policy.
    fn measure_plain(&self, text: &str, family: &str, size: f32) -> crate::text::TextExtents {
        let m = measure_plain_text(text, family, size, false, false, self.policy);
        crate::text::TextExtents {
            width: m.width,
            ascent: m.ascent,
            descent: m.descent,
        }
    }

    /// The line ascent and descent the regular face this measure draws
    /// `family` with states at `size` (the handwritten face in sketch mode).
    fn font_line(&self, family: &str, size: f32) -> crate::text::TextExtents {
        font_line_metrics(family, size, self.policy)
    }
}

/// Compute the real rendered bounding box of `rt` using glyph measurements.
/// Mirrors `draw_rich_text` for segment handling, styles, sub/superscripts,
/// underline, and `'\n'` line breaks.
pub fn measure_rich_text(rt: &RichText, policy: FontPolicy) -> TextMetrics {
    if rt.segments.is_empty() {
        return TextMetrics {
            width: 0.0,
            ascent: 0.0,
            descent: 0.0,
        };
    }

    let metrics = layout_doc(rt, policy).line_metrics;
    let width = block_width(&metrics);
    let ascent = metrics[0].ascent;
    // Everything below the first baseline: accumulate the same baseline
    // advances `draw_rich_text` uses, then the last line's own descent.
    let mut below = 0.0f32;
    for i in 1..metrics.len() {
        below += line_advance(&metrics[i - 1], &metrics[i], rt);
    }
    let descent = below + metrics.last().map(|m| m.descent).unwrap_or(0.0);

    TextMetrics {
        width,
        ascent,
        descent,
    }
}

// Private helpers.

/// Effective base size of a segment: the per-segment `font_size` override
/// when present, the document-level `RichText.font_size` otherwise. The
/// script layout ([`script_placement`]) applies on top.
fn segment_base_size(seg: &RichSegment, rt: &RichText) -> f32 {
    seg.font_size.unwrap_or(rt.font_size)
}

// Script layout.

/// Script size as a fraction of the base font size.
const SCRIPT_SIZE_RATIO: f32 = 0.65;
/// Superscript baseline shift as a fraction of the base font size (y down,
/// so negative raises).
const SUPERSCRIPT_SHIFT_RATIO: f32 = -0.5;
/// Subscript baseline shift as a fraction of the base font size (drops).
const SUBSCRIPT_SHIFT_RATIO: f32 = 0.25;
/// Horizontal gap before a script glyph, as a fraction of the base font
/// size. Prevents visual collision from italic overhang or size mismatch
/// with the preceding glyph.
const SCRIPT_KERN_RATIO: f32 = 0.08;

/// Where a glyph sits against the baseline of the text around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScriptPosition {
    /// On the baseline, at the base size.
    Base,
    /// Raised and reduced: an exponent, the superscript slot of a script.
    Superscript,
    /// Dropped and reduced: an index, the subscript slot of a script.
    Subscript,
}

impl ScriptPosition {
    /// Both positions at once, as the segment flags combine: superscript
    /// wins when either is a superscript, as it always has; a script is not
    /// raised or dropped twice.
    fn with(self, other: ScriptPosition) -> Self {
        match (self, other) {
            (ScriptPosition::Superscript, _) | (_, ScriptPosition::Superscript) => {
                ScriptPosition::Superscript
            }
            (ScriptPosition::Subscript, _) | (_, ScriptPosition::Subscript) => {
                ScriptPosition::Subscript
            }
            _ => ScriptPosition::Base,
        }
    }
}

/// What a segment draws: the character and the script position it sits at.
///
/// The one place segment text is normalized for drawing (#353). A Unicode
/// superscript or subscript character (`⁻`, `²`, `₀`, …) draws as its base
/// character at the superscript or subscript position, through the table
/// the string conversions use ([`crate::text::unicode_script_char`]),
/// whether or not some installed face has the character itself; the bundled
/// faces lack several of them, so native, WASM and every CI host draw the
/// same pixels. The stored segment keeps its character: this is
/// appearance, not data.
///
/// Every path that turns segments into glyphs reads the character and the
/// position from here: [`place_cell`] (canvas raster, measurement, the
/// label rasters, and the SVG and PDF export, which all place through it)
/// and the math layout's leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DrawnChar {
    /// The character to draw, before the segment's character set maps it
    /// ([`crate::text::CharSet::glyph_char`]).
    pub(crate) text: char,
    /// Where it sits against the baseline.
    pub(crate) position: ScriptPosition,
}

impl DrawnChar {
    /// The character alone: a Unicode super- or subscript character as its
    /// base character at its position, any other character as itself on
    /// the baseline.
    pub(crate) fn of_char(c: char) -> Self {
        use crate::text::{UnicodeScript, unicode_script_char};
        match unicode_script_char(c) {
            Some((text, UnicodeScript::Superscript)) => DrawnChar {
                text,
                position: ScriptPosition::Superscript,
            },
            Some((text, UnicodeScript::Subscript)) => DrawnChar {
                text,
                position: ScriptPosition::Subscript,
            },
            None => DrawnChar {
                text: c,
                position: ScriptPosition::Base,
            },
        }
    }

    /// A segment: its character as [`DrawnChar::of_char`] maps it, with
    /// the segment's own flags combined in ([`ScriptPosition::with`]): a
    /// `⁻` in a superscript segment is raised once.
    pub(crate) fn of(seg: &RichSegment) -> Self {
        let flags = if seg.superscript {
            ScriptPosition::Superscript
        } else if seg.subscript {
            ScriptPosition::Subscript
        } else {
            ScriptPosition::Base
        };
        let c = DrawnChar::of_char(seg.text);
        DrawnChar {
            position: flags.with(c.position),
            ..c
        }
    }
}

/// How a glyph at a [`ScriptPosition`] is placed: computed by
/// [`script_placement`] from the base font size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScriptPlacement {
    /// Font size the glyph is drawn and measured at.
    pub(crate) size: f32,
    /// Shift of the glyph's baseline from the line's baseline, y down:
    /// negative raises.
    pub(crate) shift: f32,
    /// Gap the pen advances before the glyph.
    pub(crate) kern_before: f32,
}

impl ScriptPlacement {
    /// The pen advance of a glyph whose own advance at `size` is
    /// `glyph_advance`: the gap before it, then the glyph.
    pub(crate) fn advance(self, glyph_advance: f32) -> f32 {
        self.kern_before + glyph_advance
    }
}

/// The script layout: size ratio, raise or drop, and the gap before the
/// glyph, for a glyph at `position` next to text of font size `base`.
///
/// This is the one place scripts are laid out. Rich-text segments with the
/// `superscript` / `subscript` flags (titles, legends, annotations and the
/// `LabelFormat::Power` tick-label exponents, which are such segments) are
/// measured and drawn through it, and the math `Scripts` node of #45 calls
/// it for its superscript and subscript slots, so the flags and the node
/// place scripts with the same pixels.
pub(crate) fn script_placement(position: ScriptPosition, base: f32) -> ScriptPlacement {
    match position {
        ScriptPosition::Base => ScriptPlacement {
            size: base,
            shift: 0.0,
            kern_before: 0.0,
        },
        ScriptPosition::Superscript => ScriptPlacement {
            size: base * SCRIPT_SIZE_RATIO,
            shift: base * SUPERSCRIPT_SHIFT_RATIO,
            kern_before: base * SCRIPT_KERN_RATIO,
        },
        ScriptPosition::Subscript => ScriptPlacement {
            size: base * SCRIPT_SIZE_RATIO,
            shift: base * SUBSCRIPT_SHIFT_RATIO,
            kern_before: base * SCRIPT_KERN_RATIO,
        },
    }
}

// Plain (single-style) text rendering — used for tick labels etc.
// Shares the same font resolution and per-glyph fallback as RichText via
// `glyph_font`.

/// Draw single-style text at `origin` (left, baseline). A glyph above
/// `MAX_GLYPH_PX` is an error.
#[allow(clippy::too_many_arguments)]
pub fn draw_plain_text(
    canvas: &mut Canvas,
    text: &str,
    origin: (f32, f32),
    color: Color,
    family: &str,
    size: f32,
    bold: bool,
    italic: bool,
    policy: FontPolicy,
) -> crate::Result<()> {
    draw_plain_text_at(
        canvas, text, origin, color, family, size, bold, italic, policy, 1.0,
    )
}

/// [`draw_plain_text`] for a text whose size carries `pixel_scale` pixels
/// per logical pixel: hinted only at 1x (#357, [`draw_rich_text_at`]).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_plain_text_at(
    canvas: &mut Canvas,
    text: &str,
    origin: (f32, f32),
    color: Color,
    family: &str,
    size: f32,
    bold: bool,
    italic: bool,
    policy: FontPolicy,
    pixel_scale: f32,
) -> crate::Result<()> {
    let mut sink = CanvasSink::at(canvas, pixel_scale);
    place_plain_text(
        &mut sink, text, origin, color, family, size, bold, italic, policy,
    );
    sink.finish()
}

/// The placement of [`draw_plain_text`]: each character's glyph, from the
/// face the policy resolves for it, at its pen, handed to `sink`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn place_plain_text(
    sink: &mut dyn GlyphSink,
    text: &str,
    origin: (f32, f32),
    color: Color,
    family: &str,
    size: f32,
    bold: bool,
    italic: bool,
    policy: FontPolicy,
) {
    let (mut pen_x, baseline) = origin;
    for ch in text.chars() {
        let Some(font) = glyph_font(policy, family, bold, italic, ch) else {
            sink.no_font(policy.role());
            continue;
        };
        let glyph = font.charmap().map(ch);
        sink.source_char(ch);
        sink.glyph(font, glyph, size, false, (pen_x, baseline), &color);
        pen_x += glyph_extents_id(font, size, glyph).advance;
    }
}

/// Whether a regular plain text of `family` at `size` pixels draws without
/// an error whatever its characters (#589): the size is one a glyph is
/// rasterized at ([`MAX_GLYPH_PX`]) and a face resolves for the family, so
/// [`glyph_font`] finds a face for every character. The canvas sink skips a
/// text it would paint nowhere only then, so a text that fails to draw
/// fails wherever it is placed.
pub(crate) fn plain_text_draws(family: &str, size: f32, policy: FontPolicy) -> bool {
    let hand = match policy {
        FontPolicy::Handwritten => handwritten_font(false, false),
        FontPolicy::Standard => None,
    };
    size <= MAX_GLYPH_PX && (hand.is_some() || resolve_font(family, false, false).is_some())
}

/// Return the advance width and measured vertical extent of single-style text.
pub fn measure_plain_text(
    text: &str,
    family: &str,
    size: f32,
    bold: bool,
    italic: bool,
    policy: FontPolicy,
) -> TextMetrics {
    let mut width = 0.0f32;
    let mut max_ascent = 0.0f32;
    let mut max_descent = 0.0f32;
    for ch in text.chars() {
        // A character no face draws measures empty; its draw fails (#525).
        let Some(font) = glyph_font(policy, family, bold, italic, ch) else {
            continue;
        };
        let g = glyph_extents(font, size, ch);
        width += g.advance;
        max_ascent = max_ascent.max(-g.ink_top);
        max_descent = max_descent.max(g.ink_bottom);
    }
    TextMetrics {
        width,
        ascent: max_ascent,
        descent: max_descent,
    }
}

/// The line ascent and descent the regular face `family` resolves to in
/// `policy` states at `size` (the handwritten face in sketch mode): how far
/// a line of it reaches above and below its baseline whatever its letters.
/// `width` is 0.
pub(crate) fn font_line_metrics(family: &str, size: f32, policy: FontPolicy) -> TextMetrics {
    let font = match policy {
        FontPolicy::Handwritten => handwritten_font(false, false),
        FontPolicy::Standard => None,
    }
    .or_else(|| resolve_font(family, false, false));
    // No face at all: an empty line; its draw fails with `NoFont` (#525).
    let Some(font) = font else {
        return TextMetrics {
            width: 0.0,
            ascent: 0.0,
            descent: 0.0,
        };
    };
    let m = font.metrics(&[]).scale(size);
    TextMetrics {
        width: 0.0,
        ascent: m.ascent,
        descent: m.descent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{CharSet, TextAlign, rich_segments_from_text};

    thread_local! {
        /// Test support: hint glyphs at script positions as before #357, so
        /// a test can draw the earlier pixels beside the current ones.
        pub(super) static SCRIPTS_HINTED: std::cell::Cell<bool> =
            const { std::cell::Cell::new(false) };
    }

    /// `rt` drawn on a fresh canvas with scripts hinted as before #357
    /// (`hinted`) or as now.
    fn draw_scripts(rt: &RichText, hinted: bool) -> Vec<u8> {
        SCRIPTS_HINTED.with(|cell| cell.set(hinted));
        let mut canvas = Canvas::new(640, 96).unwrap();
        draw_rich_text(&mut canvas, rt, (8.0, 64.0), FontPolicy::Standard).unwrap();
        SCRIPTS_HINTED.with(|cell| cell.set(false));
        canvas.into_rgba()
    }

    // #357 (I5, option 1): glyphs at a script position are no longer hinted.
    // Appearance only: on the labels the change touches (Grotrian Ar and Cu
    // terms and configurations, a Feynman label with charges, a math x², and
    // the #358 Unicode scripts), the pixels stay within a pinned tolerance of
    // the hinted drawing: the mean colour difference over the inked pixels
    // and its 99th percentile. Base text is drawn exactly as before, the
    // layout (advances) does not move, and the scripts do change.
    #[test]
    fn unhinted_scripts_stay_within_the_appearance_tolerance() {
        let labels = [
            "3p$^{5}$ $^{2}$P°$_{3/2}$ core",
            "Ar II $^{2}$P°$_{3/2}$  15.760 eV",
            "4p$_{3/2}$ 1s$^{2}$ 3p$^{6}$",
            "3d$^{9}$4s4p $^{4}$P°",
            "Cu II 3d$^{10}$ $^{1}$S  7.726 eV",
            "W⁻ → e⁻ ν̄ₑ, μ⁺μ⁻",
            "$x^2 + y_1$",
            "e⁻ e⁺ ⁽ⁿ⁾ ₍₂₎",
        ];
        let mut changed = 0usize;
        for size in [16.0f32, 20.0, 24.0, 48.0] {
            for text in labels {
                let rt = RichText::from_label(text, Color::BLACK, size, "");
                let before = draw_scripts(&rt, true);
                let after = draw_scripts(&rt, false);
                let mut diffs: Vec<u32> = before
                    .chunks_exact(4)
                    .zip(after.chunks_exact(4))
                    .filter(|(a, b)| a[3] > 0 || b[3] > 0)
                    .map(|(a, b)| (0..4).map(|k| a[k].abs_diff(b[k]) as u32).max().unwrap())
                    .collect();
                assert!(!diffs.is_empty(), "{text} at {size}: drawn");
                diffs.sort_unstable();
                let mean = diffs.iter().sum::<u32>() as f64 / diffs.len() as f64;
                let p99 = diffs[(diffs.len() - 1) * 99 / 100];
                changed += usize::from(before != after);
                eprintln!("{text:?} at {size}: mean {mean:.2}, p99 {p99}");
                assert!(mean <= MEAN_LIMIT, "{text} at {size}: mean {mean:.2}");
                assert!(p99 <= P99_LIMIT, "{text} at {size}: p99 {p99}");
                // The layout does not move.
                SCRIPTS_HINTED.with(|cell| cell.set(true));
                let hinted = measure_rich_text_std(&rt).width;
                SCRIPTS_HINTED.with(|cell| cell.set(false));
                assert_eq!(measure_rich_text_std(&rt).width, hinted, "{text}");
            }
        }
        assert!(changed > 0, "the scripts are drawn unhinted");
        // Base text is drawn as before.
        let base = RichText::from_label("Energy (eV) 4p 3d", Color::BLACK, 20.0, "");
        assert_eq!(draw_scripts(&base, true), draw_scripts(&base, false));
    }

    /// The pinned tolerance of
    /// [`unhinted_scripts_stay_within_the_appearance_tolerance`], measured on
    /// lavapipe's CPU raster (the canvas does not depend on the GPU): the
    /// largest mean is 25.4 (the line of #358 Unicode scripts at 24 px,
    /// nearly every glyph a script) and the labels' at most 6.6; the 99th
    /// percentile reaches 186, the script glyphs' edges moving within one
    /// pixel without the grid fit. The scaled sizes (48 px) are unhinted
    /// either way and draw the same.
    const MEAN_LIMIT: f64 = 30.0;
    const P99_LIMIT: u32 = 200;

    fn measure_rich_text_std(rt: &RichText) -> TextMetrics {
        measure_rich_text(rt, FontPolicy::Standard)
    }

    /// #825: a text's line height sets the advance between its lines. A
    /// legend of three entries is two advances taller than one entry, the
    /// default keeps the spacing every text had (so older documents measure
    /// the same), and a tight height never lets two lines' ink overlap.
    #[test]
    fn line_height_sets_the_advance_between_lines() {
        let rt = |height: Option<f32>| {
            let mut t = RichText::plain("Ag\nAg\nAg", Color::BLACK, 20.0, "");
            t.line_height_em = height;
            t
        };
        let one = measure_rich_text_std(&RichText::plain("Ag", Color::BLACK, 20.0, ""));
        let height = |m: TextMetrics| m.ascent + m.descent;
        let default = measure_rich_text_std(&rt(None));
        // Before the field: the advance of `line_advance` without a height.
        let ink = one.descent + one.ascent;
        let before = (ink + 20.0 * LINE_SKIP_EM).max(20.0 * 1.15);
        assert!((height(default) - height(one) - 2.0 * before).abs() < 0.5);
        let loose = measure_rich_text_std(&rt(Some(2.5)));
        assert!(
            (height(loose) - height(one) - 2.0 * 2.5 * 20.0).abs() < 0.5,
            "2.5 font sizes per line: {} vs one line {}",
            height(loose),
            height(one)
        );
        let tight = measure_rich_text_std(&rt(Some(0.8)));
        assert!(height(tight) < height(default));
        // Lines touch at most: each advance is at least their ink.
        assert!(height(tight) >= height(one) + 2.0 * (one.ascent + one.descent) * 0.5 - 0.5);
        assert!(height(tight) - height(one) >= 2.0 * 0.8 * 20.0 - 0.5);
    }

    /// #825: an outlined swatch draws its outline inside the glyph's
    /// square, in the outline's colour, and leaves the fill inside; the
    /// measured box does not grow.
    #[test]
    fn a_swatch_outline_rims_the_square_inside_its_ink() {
        let fill = Color::rgb(1.0, 0.0, 0.0);
        let rim = Color::rgb(0.0, 0.0, 1.0);
        let swatch = |outline: Option<model::SwatchOutline>| {
            RichText::new(
                vec![
                    RichSegment::fielded('\u{25A0}', 1.6, Some(fill)).with_swatch_outline(outline),
                ],
                Color::BLACK,
                40.0,
                "",
            )
        };
        let outline = model::SwatchOutline {
            color: rim,
            width_em: 0.1,
        };
        let plain = measure_rich_text_std(&swatch(None));
        let outlined = measure_rich_text_std(&swatch(Some(outline)));
        assert_eq!(
            (plain.width, plain.ascent, plain.descent),
            (outlined.width, outlined.ascent, outlined.descent)
        );
        let count = |rt: &RichText| {
            let mut canvas = Canvas::new(120, 80).unwrap();
            draw_rich_text(&mut canvas, rt, (10.0, 60.0), FontPolicy::Standard).unwrap();
            let px = canvas.into_rgba();
            let blue = px
                .chunks_exact(4)
                .filter(|p| p[2] > 200 && p[0] < 60 && p[3] > 200)
                .count();
            let red = px
                .chunks_exact(4)
                .filter(|p| p[0] > 200 && p[2] < 60 && p[3] > 200)
                .count();
            (blue, red)
        };
        let (blue_plain, red_plain) = count(&swatch(None));
        let (blue, red) = count(&swatch(Some(outline)));
        assert_eq!(blue_plain, 0);
        // A 4 px rim around the square: over a hundred pixels.
        assert!(blue > 100, "the outline draws: {blue} px");
        assert!(
            red > 0 && red < red_plain,
            "the fill stays inside: {red} of {red_plain}"
        );
    }

    // The handwritten policy must force the bundled Dewdrop Pen for covered
    // glyphs — different metrics from Liberation prove the swap — while
    // uncovered glyphs (CJK) fall back per character to the standard chain,
    // so sketch charts never render tofu and CJK metrics stay identical.
    #[test]
    fn handwritten_policy_swaps_covered_glyphs_and_falls_back_per_char() {
        // A registration between the two glyph-level lookups below would
        // redo the fallback decision for '가' with a fresh `FontRef`.
        let _font_registration = FONT_REGISTRATION_TEST_LOCK
            .lock()
            .expect("font registration test lock poisoned");
        let std_m = measure_plain_text("Agile 42", "", 20.0, false, false, FontPolicy::Standard);
        let hand_m =
            measure_plain_text("Agile 42", "", 20.0, false, false, FontPolicy::Handwritten);
        assert!(
            (std_m.width - hand_m.width).abs() > 0.5,
            "handwritten policy must change latin advance: std {} vs hand {}",
            std_m.width,
            hand_m.width
        );

        // Dewdrop Pen has no Hangul coverage — per-char fallback must yield
        // the exact standard-chain metrics.
        let std_k = measure_plain_text("가나다", "", 20.0, false, false, FontPolicy::Standard);
        let hand_k = measure_plain_text("가나다", "", 20.0, false, false, FontPolicy::Handwritten);
        assert_eq!(
            std_k, hand_k,
            "uncovered glyphs must fall back per character"
        );

        // Glyph-level: covered chars resolve to the handwritten face, the
        // rest to the standard chain (including its per-glyph fallback).
        assert_eq!(
            glyph_font(FontPolicy::Handwritten, "", false, false, 'A')
                .unwrap()
                .key,
            handwritten_font(false, false).unwrap().key,
        );
        assert_eq!(
            glyph_font(FontPolicy::Handwritten, "", false, false, '가')
                .unwrap()
                .key,
            glyph_font(FontPolicy::Standard, "", false, false, '가')
                .unwrap()
                .key,
        );
        // Each (bold, italic) style maps to its own bundled face (#525):
        // real weights and a real italic, not synthetic ones.
        for (bold, italic) in STYLES {
            assert_eq!(
                glyph_font(FontPolicy::Handwritten, "", bold, italic, 'A')
                    .unwrap()
                    .key,
                handwritten_font(bold, italic).unwrap().key,
                "bold={bold} italic={italic}"
            );
        }
        let keys = STYLES.map(|(bold, italic)| handwritten_font(bold, italic).unwrap().key);
        for (i, a) in keys.iter().enumerate() {
            for b in &keys[i + 1..] {
                assert_ne!(a, b, "the four handwritten styles are four faces");
            }
        }
    }

    // FontPolicy derives from the chart draw style: sketch forces the
    // handwritten face, precise keeps the standard chain.
    #[test]
    fn font_policy_follows_draw_style() {
        use crate::config::{DrawStyle, SketchOptions};
        assert_eq!(
            FontPolicy::for_style(&DrawStyle::Precise),
            FontPolicy::Standard
        );
        assert_eq!(
            FontPolicy::for_style(&DrawStyle::Sketch(SketchOptions::default())),
            FontPolicy::Handwritten,
        );
    }

    // The bundled-font glyph path must produce real ink: positive metrics
    // from measurement and non-transparent pixels from drawing.
    /// Glyph ink must scale ~linearly with the requested size across the
    /// hinting cutoff — the regression shape of the macOS field report
    /// where a hint program blew specific glyphs ('e', 't') up to several
    /// times their size at one specific ppem (51 / retina 102). A healthy
    /// pipeline keeps mask_height / size inside loose cap-height bounds at
    /// EVERY size; a hinting blowup lands far outside them.
    #[test]
    fn glyph_ink_stays_proportional_across_sizes() {
        for ch in ['e', 't', 'R', 'z'] {
            for size in [12.0_f32, 24.0, 32.0, 33.0, 40.0, 51.0, 64.0, 102.0] {
                let font = glyph_font(FontPolicy::Standard, "", false, false, ch).unwrap();
                let mut seen = None;
                let hint = glyph_hinting(font, size, 1.0, false);
                with_glyph_mask_id(font, size, font.charmap().map(ch), 0, hint, |m| {
                    seen = Some((m.width, m.height))
                })
                .unwrap();
                let (w, h) = seen.expect("basic Latin glyph must rasterize");
                let rel_h = h as f32 / size;
                let rel_w = w as f32 / size;
                assert!(
                    (0.2..=1.2).contains(&rel_h) && (0.1..=1.2).contains(&rel_w),
                    "glyph '{ch}' at size {size}: mask {w}x{h} is out of proportion \
                     (rel {rel_w:.2}x{rel_h:.2}) — hinting blowup?"
                );
            }
        }
    }

    #[test]
    fn plain_text_measures_and_rasterizes_ink() {
        let m = measure_plain_text("123", "", 18.0, false, false, FontPolicy::Standard);
        assert!(m.width > 10.0, "advance too small: {}", m.width);
        assert!(m.ascent > 5.0, "ascent too small: {}", m.ascent);

        let mut canvas = Canvas::new(60, 30).unwrap();
        draw_plain_text(
            &mut canvas,
            "123",
            (5.0, 22.0),
            Color::BLACK,
            "",
            18.0,
            false,
            false,
            FontPolicy::Standard,
        )
        .unwrap();
        let rgba = canvas.into_rgba();
        let inked = rgba.chunks_exact(4).filter(|p| p[3] > 0).count();
        assert!(inked > 20, "expected glyph pixels, got {inked}");
    }

    // Subscript segments shift below the baseline: 'V₀' must grow descent
    // versus plain 'V0' while keeping the digit smaller than full size.
    #[test]
    fn rich_text_subscript_drops_below_baseline() {
        let mk = |s: &str| {
            RichText::new(
                rich_segments_from_text(s),
                Color::BLACK,
                18.0,
                String::new(),
            )
        };
        let plain = measure_rich_text_std(&mk("V0"));
        let sub = measure_rich_text_std(&mk("V₀"));
        assert!(
            sub.descent > plain.descent,
            "subscript must extend below the baseline"
        );
        assert!(
            sub.width < plain.width,
            "subscript digit renders at reduced size"
        );
    }

    // register_font_bytes makes a family resolvable at runtime: before
    // registration an unknown family falls back to the embedded font, after
    // registration it resolves to the registered face (distinct CacheKey).
    // Liberation Sans bytes double as the fixture under an alias-free name.
    #[test]
    fn register_font_bytes_resolves_new_family_and_publishes_generation() {
        let _font_registration = FONT_REGISTRATION_TEST_LOCK
            .lock()
            .expect("font registration test lock poisoned");
        let before_invalid = font_generation();
        assert!(
            register_font_bytes(vec![1, 2, 3]).is_err(),
            "garbage must not register"
        );
        assert_eq!(
            font_generation(),
            before_invalid,
            "parse failure must not publish a font generation"
        );

        let fallback = resolve_font("Liberation Sans", false, false);
        let before_success = font_generation();
        let families = register_font_bytes(EMBEDDED_REGULAR.to_vec()).unwrap();
        assert_eq!(families, ["Liberation Sans"]);
        assert_eq!(
            font_generation(),
            before_success.checked_add(1).unwrap(),
            "successful registration must publish exactly one generation"
        );
        let after_success = font_generation();
        let duplicate = register_font_bytes(EMBEDDED_REGULAR.to_vec()).unwrap();
        assert_eq!(duplicate, families);
        assert_eq!(
            font_generation(),
            after_success,
            "registering identical bytes must not publish another generation"
        );

        let resolved = resolve_font("Liberation Sans", false, false).unwrap();
        let embedded = embedded_font(false, false).unwrap();
        assert_ne!(
            resolved.key, embedded.key,
            "registered face must win over the embedded fallback"
        );
        // Note: `fallback` may have come from the system DB on native hosts
        // that ship Liberation Sans; only the embedded-vs-registered relation
        // is asserted, plus that pre-registration resolution succeeded.
        let _ = fallback;
    }

    #[test]
    fn font_family_available_reports_what_resolution_finds() {
        let _font_registration = FONT_REGISTRATION_TEST_LOCK
            .lock()
            .expect("font registration test lock poisoned");
        assert!(font_family_available(""), "empty names the bundled face");
        assert!(font_family_available(BUNDLED_FAMILY));
        assert!(!font_family_available("Definitely Not A Font"));
        assert!(
            !font_family_available("liberation sans"),
            "matching is resolution's exact, case-sensitive family match"
        );
        assert!(!font_family_available("sans-serif"));

        // A registered family becomes available.
        let families = register_font_bytes(HANDWRITTEN_REGULAR.to_vec()).unwrap();
        assert_eq!(families, ["Dewdrop Pen"]);
        assert!(font_family_available("Dewdrop Pen"));
        // And it is the face resolution now returns, not the fallback.
        assert_ne!(
            resolve_font("Dewdrop Pen", false, false).unwrap().key,
            embedded_font(false, false).unwrap().key
        );
    }

    #[test]
    fn font_generation_exhaustion_is_fail_closed_before_registry_mutation() {
        let fonts = FontRegistry::new();

        let error = fonts
            .register(FontBytes::Owned(EMBEDDED_REGULAR.to_vec()), u64::MAX)
            .expect_err("exhausted generation must reject registration");

        assert!(matches!(
            error,
            crate::FiggyError::CounterExhausted {
                counter: "font generation"
            }
        ));
        assert_eq!(fonts.fonts.load().db.faces().count(), 0);
        assert!(fonts.registered.lock().unwrap().is_empty());
    }

    #[test]
    fn a_file_without_a_usable_face_is_refused_without_publishing() {
        let fonts = FontRegistry::new();
        let error = fonts
            .register(FontBytes::Owned(b"not a font".to_vec()), 0)
            .expect_err("bytes that are no font must be refused");
        assert!(matches!(error, crate::FiggyError::InvalidFont { .. }));
        assert_eq!(fonts.fonts.load().db.faces().count(), 0);
        assert!(fonts.registered.lock().unwrap().is_empty());
    }

    #[test]
    fn identical_font_bytes_are_stored_once() {
        let fonts = FontRegistry::new();
        let bytes = EMBEDDED_REGULAR.to_vec();

        let (first_families, first_generation) =
            fonts.register(FontBytes::Owned(bytes.clone()), 41).unwrap();
        let face_count = fonts.fonts.load().db.faces().count();
        let (second_families, second_generation) =
            fonts.register(FontBytes::Owned(bytes), 42).unwrap();

        assert_eq!(first_families, ["Liberation Sans"]);
        assert_eq!(second_families, first_families);
        assert_eq!(first_generation, Some(42));
        assert_eq!(second_generation, None);
        assert_eq!(fonts.registered.lock().unwrap().len(), 1);
        assert_eq!(
            fonts.fonts.load().db.faces().count(),
            face_count,
            "identical bytes must not add duplicate fontdb faces"
        );

        let first_face = fonts
            .fonts
            .load()
            .lookup("Liberation Sans", false, false)
            .unwrap();
        let second_face = fonts
            .fonts
            .load()
            .lookup("Liberation Sans", false, false)
            .unwrap();
        assert_eq!(second_face.data.as_ptr(), first_face.data.as_ptr());
        assert_eq!(
            second_face.key, first_face.key,
            "one parsed face, one cache key"
        );
    }

    /// A registered face is parsed over the one copy of the file the registry
    /// keeps: the face's data is that copy, not a second one (#160).
    #[test]
    fn a_registered_face_reads_the_registered_bytes_themselves() {
        let fonts = FontRegistry::new();
        fonts
            .register(FontBytes::Owned(EMBEDDED_BOLD.to_vec()), 0)
            .unwrap();
        let face = fonts
            .fonts
            .load()
            .lookup("Liberation Sans", true, false)
            .unwrap();
        let registered = fonts.registered.lock().unwrap();
        let (&bytes, _) = registered.iter().next().unwrap();
        assert_eq!(face.data.as_ptr(), bytes.as_ptr());
        assert_eq!(face.data.len(), bytes.len());
    }

    /// A static registration reads the caller's slice itself: the face's
    /// data is the slice, nothing is copied or leaked (#833). The same bytes
    /// registered as a vector afterwards are the same registration, and a
    /// slice with no usable face is refused.
    #[test]
    fn a_static_registration_reads_the_slice_in_place() {
        let fonts = FontRegistry::new();
        let (families, generation) = fonts.register(FontBytes::Static(EMBEDDED_BOLD), 0).unwrap();
        assert_eq!(families, ["Liberation Sans"]);
        assert_eq!(generation, Some(1));
        let face = fonts
            .fonts
            .load()
            .lookup("Liberation Sans", true, false)
            .unwrap();
        assert_eq!(face.data.as_ptr(), EMBEDDED_BOLD.as_ptr());
        assert_eq!(face.data.len(), EMBEDDED_BOLD.len());
        let (again, repeat) = fonts
            .register(FontBytes::Owned(EMBEDDED_BOLD.to_vec()), 1)
            .unwrap();
        assert_eq!((again, repeat), (families, None));
        assert!(matches!(
            fonts.register(FontBytes::Static(b"not a font"), 1),
            Err(crate::FiggyError::InvalidFont { .. })
        ));
    }

    /// Readers holding the snapshot from before a registration keep it whole,
    /// and the next read sees the new font.
    #[test]
    fn a_registration_publishes_a_new_snapshot_and_keeps_the_old_one_readable() {
        let fonts = FontRegistry::new();
        let before = fonts.fonts.load_full();
        fonts
            .register(FontBytes::Owned(EMBEDDED_ITALIC.to_vec()), 0)
            .unwrap();
        assert!(before.lookup("Liberation Sans", false, true).is_none());
        assert!(
            fonts
                .fonts
                .load()
                .lookup("Liberation Sans", false, true)
                .is_some()
        );
    }

    const STYLES: [(bool, bool); 4] = [(false, false), (true, false), (false, true), (true, true)];
    const FALLBACK_SIZE: f32 = 24.0;
    /// A noncharacter no face maps, so it draws the primary face's `.notdef`.
    const NOTDEF_TEXT: &str = "\u{10FFFF}";

    /// Draw single-style `runs` of (text, left x) onto one fresh canvas, in
    /// order, on a shared baseline.
    fn draw_runs(
        runs: &[(&str, f32)],
        family: &str,
        bold: bool,
        italic: bool,
        policy: FontPolicy,
    ) -> Vec<u8> {
        let mut canvas = Canvas::new(160, 40).unwrap();
        for &(text, x) in runs {
            draw_plain_text(
                &mut canvas,
                text,
                (x, 28.0),
                Color::BLACK,
                family,
                FALLBACK_SIZE,
                bold,
                italic,
                policy,
            )
            .unwrap();
        }
        canvas.into_rgba()
    }

    fn has_ink(rgba: &[u8]) -> bool {
        rgba.chunks_exact(4).any(|p| p[3] > 0)
    }

    // A character a registered family lacks (Dewdrop Pen has no
    // Cyrillic) takes a face that draws it: measurement advances exactly as far
    // as drawing does, and the ink is not Dewdrop Pen's `.notdef` box.
    #[test]
    fn missing_glyph_in_registered_family_measures_as_it_draws() {
        let _font_registration = FONT_REGISTRATION_TEST_LOCK
            .lock()
            .expect("font registration test lock poisoned");
        let families = register_font_bytes(HANDWRITTEN_REGULAR.to_vec()).unwrap();
        assert_eq!(families, ["Dewdrop Pen"]);
        for (bold, italic) in STYLES {
            let policy = FontPolicy::Standard;
            let measure = |text: &str| {
                measure_plain_text(text, "Dewdrop Pen", FALLBACK_SIZE, bold, italic, policy)
            };
            let draw = |runs: &[(&str, f32)]| draw_runs(runs, "Dewdrop Pen", bold, italic, policy);
            let alpha = measure("Ж");
            assert!(
                draw(&[("ЖX", 4.0)]) == draw(&[("Ж", 4.0), ("X", 4.0 + alpha.width)]),
                "the pen after 'Ж' (bold={bold} italic={italic}) must sit where \
                 measurement ends it"
            );
            let mut segments = rich_segments_from_text("Ж");
            segments[0].bold = bold;
            segments[0].italic = italic;
            let rich = RichText::new(
                segments,
                Color::BLACK,
                FALLBACK_SIZE,
                "Dewdrop Pen".to_string(),
            )
            .with_align(crate::text::TextAlign::Left);
            assert_eq!(measure_rich_text(&rich, policy).width, alpha.width);

            let drawn = draw(&[("Ж", 4.0)]);
            assert!(has_ink(&drawn), "fallback 'Ж' must ink");
            assert!(
                drawn != draw(&[(NOTDEF_TEXT, 4.0)]),
                "'Ж' (bold={bold} italic={italic}) must not be the .notdef box"
            );
            assert_ne!(alpha, measure(NOTDEF_TEXT));
        }
    }

    // The per-glyph fallback sits behind the handwritten face: under the
    // sketch policy every glyph Dewdrop Pen covers keeps the bundled
    // handwritten face whatever the family — including a registered copy of
    // Dewdrop Pen, which rasterizes differently (not emboldened).
    #[test]
    fn sketch_policy_keeps_dewdrop_pen_for_covered_glyphs() {
        let _font_registration = FONT_REGISTRATION_TEST_LOCK
            .lock()
            .expect("font registration test lock poisoned");
        register_font_bytes(HANDWRITTEN_REGULAR.to_vec()).unwrap();
        let text = "Agile 42";
        let policy = FontPolicy::Handwritten;
        for (bold, italic) in STYLES {
            let measure = |family: &str| {
                measure_plain_text(text, family, FALLBACK_SIZE, bold, italic, policy)
            };
            let draw = |family: &str| draw_runs(&[(text, 4.0)], family, bold, italic, policy);
            let standard =
                measure_plain_text(text, "", FALLBACK_SIZE, bold, italic, FontPolicy::Standard);
            assert_ne!(measure(""), standard, "fixture: sketch swaps the face");
            for family in ["Dewdrop Pen", BUNDLED_FAMILY, "Definitely Not A Font"] {
                assert_eq!(measure(family), measure(""), "{family:?} bold={bold}");
                assert!(
                    draw(family) == draw(""),
                    "{family:?} (bold={bold} italic={italic}) must keep the handwritten face"
                );
            }
        }
    }

    // A fallback decision is redone when a registration publishes a new font
    // generation. Only this test registers the Liberation Sans italic faces:
    // first the italic face is the registered match for a bold-italic 'Ж'
    // (style before weight), then the bold-italic face takes over.
    #[test]
    fn registering_a_covering_face_changes_the_fallback() {
        let _font_registration = FONT_REGISTRATION_TEST_LOCK
            .lock()
            .expect("font registration test lock poisoned");
        register_font_bytes(HANDWRITTEN_REGULAR.to_vec()).unwrap();
        let measure = |family: &str, bold: bool, italic: bool| {
            measure_plain_text(
                "Ж",
                family,
                FALLBACK_SIZE,
                bold,
                italic,
                FontPolicy::Standard,
            )
        };
        let draw = |family: &str, bold: bool, italic: bool| {
            draw_runs(&[("Ж", 4.0)], family, bold, italic, FontPolicy::Standard)
        };
        let italic = register_font_bytes(EMBEDDED_ITALIC.to_vec()).unwrap();
        assert_eq!(italic, [BUNDLED_FAMILY]);
        let before = measure("Dewdrop Pen", true, true);
        assert_eq!(
            before,
            measure("", false, true),
            "the italic face draws 'Ж'"
        );
        assert!(draw("Dewdrop Pen", true, true) == draw("", false, true));

        let bold_italic = register_font_bytes(EMBEDDED_BOLD_ITALIC.to_vec()).unwrap();
        assert_eq!(bold_italic, [BUNDLED_FAMILY]);
        let after = measure("Dewdrop Pen", true, true);
        assert_ne!(after, before, "the new registration must be seen");
        assert_eq!(
            after,
            measure("", true, true),
            "the bold-italic face draws 'Ж'"
        );
        assert!(draw("Dewdrop Pen", true, true) == draw("", true, true));
    }

    // A zero-width space inside a run of a registered family draws nothing:
    // the face's own empty glyph, or a face's empty glyph when it lacks
    // U+200B, never a `.notdef` box.
    #[test]
    fn zero_width_space_in_a_registered_run_draws_no_box() {
        let _font_registration = FONT_REGISTRATION_TEST_LOCK
            .lock()
            .expect("font registration test lock poisoned");
        register_font_bytes(HANDWRITTEN_REGULAR.to_vec()).unwrap();
        for (family, policy) in [
            ("Dewdrop Pen", FontPolicy::Standard),
            ("Dewdrop Pen", FontPolicy::Handwritten),
            ("", FontPolicy::Handwritten),
        ] {
            let measure =
                |text: &str| measure_plain_text(text, family, FALLBACK_SIZE, false, false, policy);
            let draw = |text: &str| draw_runs(&[(text, 4.0)], family, false, false, policy);
            assert_eq!(
                measure("a\u{200B}b"),
                measure("ab"),
                "{family:?} {policy:?}"
            );
            assert!(
                draw("a\u{200B}b") == draw("ab"),
                "{family:?} {policy:?}: U+200B must draw nothing"
            );
        }
    }

    /// Whether `font` maps `ch` to a glyph with an outline. A test-local
    /// check, independent of the coverage helper the fallback chain uses.
    fn outline_drawn(font: FontRef<'_>, ch: char, scale: &mut ScaleContext) -> bool {
        let glyph = font.charmap().map(ch);
        glyph != 0
            && scale
                .builder(font)
                .size(FALLBACK_SIZE)
                .build()
                .scale_outline(glyph)
                .is_some_and(|outline| !outline.is_empty())
    }

    /// Every Unicode superscript and subscript character the string
    /// conversions map, with its base character and position.
    const UNICODE_SCRIPTS: [(char, char, ScriptPosition); 30] = {
        use ScriptPosition::{Subscript as Sub, Superscript as Sup};
        [
            ('⁰', '0', Sup),
            ('¹', '1', Sup),
            ('²', '2', Sup),
            ('³', '3', Sup),
            ('⁴', '4', Sup),
            ('⁵', '5', Sup),
            ('⁶', '6', Sup),
            ('⁷', '7', Sup),
            ('⁸', '8', Sup),
            ('⁹', '9', Sup),
            ('⁺', '+', Sup),
            ('⁻', '-', Sup),
            ('⁽', '(', Sup),
            ('⁾', ')', Sup),
            ('ⁿ', 'n', Sup),
            ('ᵗ', 't', Sup),
            ('₀', '0', Sub),
            ('₁', '1', Sub),
            ('₂', '2', Sub),
            ('₃', '3', Sub),
            ('₄', '4', Sub),
            ('₅', '5', Sub),
            ('₆', '6', Sub),
            ('₇', '7', Sub),
            ('₈', '8', Sub),
            ('₉', '9', Sub),
            ('₊', '+', Sub),
            ('₋', '-', Sub),
            ('₍', '(', Sub),
            ('₎', ')', Sub),
        ]
    };

    /// A rich text of `segments` at the fallback size in the default family.
    fn rich_of(segments: Vec<RichSegment>) -> RichText {
        RichText::new(segments, Color::BLACK, FALLBACK_SIZE, String::new())
    }

    /// A segment drawing `c` in the given style and script flags.
    fn styled(
        c: char,
        bold: bool,
        italic: bool,
        superscript: bool,
        subscript: bool,
    ) -> RichSegment {
        RichSegment::plain(c)
            .with_bold(bold)
            .with_italic(italic)
            .with_superscript(superscript)
            .with_subscript(subscript)
    }

    /// Draw rich `runs` of (text, left x) onto one fresh canvas, in order,
    /// on a shared baseline.
    fn draw_rich_runs(runs: &[(&RichText, f32)], policy: FontPolicy) -> Vec<u8> {
        let mut canvas = Canvas::new(160, 40).unwrap();
        for &(rt, x) in runs {
            draw_rich_text(&mut canvas, rt, (x, 28.0), policy).unwrap();
        }
        canvas.into_rgba()
    }

    // The draw-time map covers exactly the string conversions' table: each
    // character is its base character at its position, in a segment of
    // any flags, and every other character is itself on the baseline.
    #[test]
    fn drawn_char_maps_every_unicode_script_character() {
        for (c, base, position) in UNICODE_SCRIPTS {
            let drawn = DrawnChar::of_char(c);
            assert_eq!((drawn.text, drawn.position), (base, position), "{c}");
            let from_text = rich_segments_from_text(&c.to_string());
            assert_eq!(
                DrawnChar::of(&from_text[0]),
                drawn,
                "{c}: the string conversion and the draw-time map agree"
            );
            // Nested: the segment's own flag is not applied twice, and a
            // superscript wins over a subscript either way.
            for (sup, sub) in [(true, false), (false, true), (true, true)] {
                let want = if sup || position == ScriptPosition::Superscript {
                    ScriptPosition::Superscript
                } else {
                    ScriptPosition::Subscript
                };
                let seg = styled(c, false, false, sup, sub);
                assert_eq!(
                    DrawnChar::of(&seg),
                    DrawnChar {
                        text: base,
                        position: want
                    },
                    "{c} sup={sup} sub={sub}"
                );
            }
        }
        for c in ['-', '+', '2', 'e', 'μ', '\n', '\u{2212}'] {
            assert_eq!(
                DrawnChar::of_char(c),
                DrawnChar {
                    text: c,
                    position: ScriptPosition::Base
                }
            );
        }
    }

    // #353: U+207B, U+207A and the rest of the Unicode scripts draw as their
    // base character at the script position, the same pixels as a styled
    // base segment, on every host: the bundled Liberation Sans faces lack
    // U+207A and U+207B, installed faces do not matter, and the Dewdrop Pen
    // faces, which have them, draw the mapped base character all the same. The pen after a mapped character
    // sits where measurement ends it, and the drawing is never the .notdef
    // box.
    #[test]
    fn unicode_script_characters_draw_as_styled_base_characters() {
        let _font_registration = FONT_REGISTRATION_TEST_LOCK
            .lock()
            .expect("font registration test lock poisoned");
        let mut scale = ScaleContext::new();
        let bundled = [
            EMBEDDED_REGULAR,
            EMBEDDED_BOLD,
            EMBEDDED_ITALIC,
            EMBEDDED_BOLD_ITALIC,
        ];
        for ch in ['\u{207A}', '\u{207B}'] {
            for bytes in bundled {
                let font = FontRef::from_index(bytes, 0).unwrap();
                assert!(!outline_drawn(font, ch, &mut scale), "fixture: {ch}");
            }
        }
        for policy in [FontPolicy::Standard, FontPolicy::Handwritten] {
            let notdef = draw_rich_runs(
                &[(&rich_of(rich_segments_from_text(NOTDEF_TEXT)), 4.0)],
                policy,
            );
            for (bold, italic) in STYLES {
                for (c, base, position) in UNICODE_SCRIPTS {
                    let sup = position == ScriptPosition::Superscript;
                    let literal = rich_of(vec![styled(c, bold, italic, false, false)]);
                    let styled_base = rich_of(vec![styled(base, bold, italic, sup, !sup)]);
                    let what = format!("{c} bold={bold} italic={italic} {policy:?}");
                    assert_eq!(
                        measure_rich_text(&literal, policy),
                        measure_rich_text(&styled_base, policy),
                        "{what}: measures as the styled base character"
                    );
                    let drawn = draw_rich_runs(&[(&literal, 4.0)], policy);
                    assert!(
                        drawn == draw_rich_runs(&[(&styled_base, 4.0)], policy),
                        "{what}: draws the styled base character's pixels"
                    );
                    assert!(
                        has_ink(&drawn) && drawn != notdef,
                        "{what}: not the .notdef box"
                    );
                }
                // The pen after a mapped run sits where measurement ends it.
                let minus = rich_of(vec![styled('⁻', bold, italic, false, false)]);
                let then_x = rich_of(vec![
                    styled('⁻', bold, italic, false, false),
                    styled('X', bold, italic, false, false),
                ]);
                let x = rich_of(vec![styled('X', bold, italic, false, false)]);
                let w = measure_rich_text(&minus, policy).width;
                assert!(
                    draw_rich_runs(&[(&then_x, 4.0)], policy)
                        == draw_rich_runs(&[(&minus, 4.0), (&x, 4.0 + w)], policy),
                    "the pen after U+207B (bold={bold} italic={italic} {policy:?}) must sit \
                     where measurement ends it"
                );
            }
        }
    }

    // Every legend symbol form must measure EXACTLY the same width at the
    // same font size — fixed fields, not glyph metrics, set the advance.
    #[test]
    fn legend_symbol_forms_share_exact_width() {
        use crate::config::{LegendEntryKind, symbol_segments};
        let mk = |kind: &LegendEntryKind| {
            RichText::new(
                symbol_segments(kind, Color::BLACK),
                Color::BLACK,
                16.0,
                String::new(),
            )
        };
        let line = measure_rich_text_std(&mk(&LegendEntryKind::Line));
        let scatter = measure_rich_text_std(&mk(&LegendEntryKind::Scatter));
        let combo = measure_rich_text_std(&mk(&LegendEntryKind::LineScatter));
        assert!(
            (line.width - 32.0).abs() < 0.01,
            "field = 2.0 em × 16 px, got {}",
            line.width
        );
        assert!((line.width - scatter.width).abs() < 0.01);
        assert!((line.width - combo.width).abs() < 0.01);

        // The rule must actually ink (nearly) the whole field — a drawn bar,
        // not a short dash glyph centered in space.
        let mut canvas = Canvas::new(48, 32).unwrap();
        draw_rich_text(
            &mut canvas,
            &mk(&LegendEntryKind::Line),
            (4.0, 20.0),
            FontPolicy::Standard,
        )
        .unwrap();
        let rgba = canvas.into_rgba();
        let ink_cols: Vec<u32> = (0..48u32)
            .filter(|&x| (0..32u32).any(|y| rgba[((y * 48 + x) * 4 + 3) as usize] > 0))
            .collect();
        let span = ink_cols.last().unwrap() - ink_cols.first().unwrap() + 1;
        assert!(
            (31..=33).contains(&span),
            "rule ink must span the whole 32 px field, got {span}"
        );
    }

    /// Every legend sign of a marker shape draws from a bundled face, not
    /// as `.notdef`: the open triangles, which Liberation Sans lacks, fall
    /// back to the bundled math face (#824), and an open triangle inks less
    /// than the filled one.
    #[cfg(all(feature = "font-sans", feature = "font-math"))]
    #[test]
    fn legend_marker_signs_draw_from_a_bundled_face() {
        use model::data_config::ScatterShape;
        let math = math_font::bundled_math_font().unwrap();
        let ink = |ch: char| {
            let mut canvas = Canvas::new(32, 32).unwrap();
            draw_plain_text(
                &mut canvas,
                &ch.to_string(),
                (4.0, 24.0),
                Color::BLACK,
                "",
                20.0,
                false,
                false,
                FontPolicy::Standard,
            )
            .unwrap();
            canvas
                .into_rgba()
                .chunks_exact(4)
                .map(|px| u32::from(px[3]))
                .sum::<u32>()
        };
        for (open, filled) in [
            (ScatterShape::Triangle, ScatterShape::TriangleFilled),
            (ScatterShape::TriangleDown, ScatterShape::TriangleDownFilled),
            (ScatterShape::TriangleLeft, ScatterShape::TriangleLeftFilled),
            (
                ScatterShape::TriangleRight,
                ScatterShape::TriangleRightFilled,
            ),
        ] {
            let (o, f) = (
                model::legend::scatter_shape_char(&open),
                model::legend::scatter_shape_char(&filled),
            );
            let face = glyph_font(FontPolicy::Standard, "", false, false, o).unwrap();
            assert!(draws(face, o), "{o} draws");
            // Liberation Sans lacks the open sign and the math face has it,
            // so with no registered face covering it (other tests in this
            // process may register one) the chain ends at the math face.
            assert!(!draws(embedded_font(false, false).unwrap(), o), "{o}");
            assert!(draws(math, o), "{o} is in the math face");
            assert!(ink(o) > 0 && ink(o) < ink(f), "{o} is open, {f} is filled");
        }
    }

    // '\t' segments are table column separators: cells after the tab start
    // at the same x on every line — the widest pre-tab cell sets the column
    // width. This is what equalizes legend symbol fields.
    #[test]
    fn rich_text_tab_aligns_columns_across_lines() {
        let mk = |s: &str| {
            RichText::new(
                rich_segments_from_text(s),
                Color::BLACK,
                16.0,
                String::new(),
            )
        };
        // Line 1 pre-tab cell ("WWW") is much wider than line 2's ("i").
        let rt = mk("WWW\tX\ni\tX");
        let m = measure_rich_text_std(&rt);
        let wide = measure_rich_text_std(&mk("WWW"));
        let x_w = measure_rich_text_std(&mk("X"));
        assert!(
            (m.width - (wide.width + x_w.width)).abs() < 0.5,
            "doc width {} must be widest cell0 {} + cell1 {}",
            m.width,
            wide.width,
            x_w.width
        );

        // Drawing: the leftmost ink of each line's second cell must agree.
        let mut canvas = Canvas::new(120, 60).unwrap();
        draw_rich_text(&mut canvas, &rt, (4.0, 18.0), FontPolicy::Standard).unwrap();
        let rgba = canvas.into_rgba();
        let leftmost_ink = |y0: u32, y1: u32| -> Option<u32> {
            (0..120u32).find(|&x| (y0..y1).any(|y| rgba[((y * 120 + x) * 4 + 3) as usize] > 0))
        };
        // Second-cell x ranges: scan only right of the widest first cell.
        let cut = (4.0 + wide.width - 0.5) as u32;
        let second_ink = |y0: u32, y1: u32| -> Option<u32> {
            (cut..120u32).find(|&x| (y0..y1).any(|y| rgba[((y * 120 + x) * 4 + 3) as usize] > 0))
        };
        let line1_x = second_ink(4, 22).expect("line 1 second cell ink");
        let line2_x = second_ink(24, 45).expect("line 2 second cell ink");
        assert!(
            line1_x.abs_diff(line2_x) <= 1,
            "second-column ink must align: line1 at {line1_x}, line2 at {line2_x}"
        );
        let _ = leftmost_ink;
    }

    fn aligned(s: &str, align: TextAlign) -> RichText {
        RichText::plain(s, Color::BLACK, 16.0, "").with_align(align)
    }

    fn draw_to_rgba(rt: &RichText, size: (u32, u32), origin: (f32, f32)) -> Vec<u8> {
        let mut canvas = Canvas::new(size.0, size.1).unwrap();
        draw_rich_text(&mut canvas, rt, origin, FontPolicy::Standard).unwrap();
        canvas.into_rgba()
    }

    /// Leftmost inked column at or right of `x0` within `rows`.
    fn leftmost_ink(rgba: &[u8], width: u32, rows: std::ops::Range<u32>, x0: u32) -> Option<u32> {
        (x0..width).find(|&x| {
            rows.clone()
                .any(|y| rgba[((y * width + x) * 4 + 3) as usize] > 0)
        })
    }

    // `Left` is the layout every text had before alignment existed. This is
    // that layout, verbatim — each line's cells at `x + col_start` — and the
    // aligned draw must reproduce it pixel for pixel, tab columns included.
    #[test]
    fn left_alignment_reproduces_the_unaligned_layout_exactly() {
        fn unaligned_draw(canvas: &mut Canvas, rt: &RichText, origin: (f32, f32)) {
            let doc = layout_doc(rt, FontPolicy::Standard);
            let (x, mut baseline) = origin;
            for (i, cells) in doc.line_cells.iter().enumerate() {
                if i > 0 {
                    baseline += line_advance(&doc.line_metrics[i - 1], &doc.line_metrics[i], rt);
                }
                for (k, cell) in cells.iter().enumerate() {
                    let cell_origin = (x + doc.col_starts[k], baseline);
                    place_cell(
                        &mut CanvasSink::at(canvas, 1.0),
                        cell,
                        rt,
                        cell_origin,
                        FontPolicy::Standard,
                    );
                }
            }
        }

        for text in [
            "WWW\tX\ni\tlonger cell\nmid",
            "short\na much longer line\n\nx",
        ] {
            let rt = aligned(text, TextAlign::Left);
            for origin in [(10.25, 30.5), (-0.0, 18.0)] {
                let mut expected = Canvas::new(300, 120).unwrap();
                unaligned_draw(&mut expected, &rt, origin);
                let expected = expected.into_rgba();
                assert!(expected.chunks_exact(4).any(|p| p[3] > 0));
                assert!(
                    draw_to_rgba(&rt, (300, 120), origin) == expected,
                    "{text:?} at {origin:?}"
                );
            }
        }
    }

    // Center/Right move each line by half/all of its slack (block width minus
    // line width). The widest line has none and stays put, and the measured
    // block envelope is the same for every alignment.
    #[test]
    fn center_and_right_offset_each_line_by_its_slack() {
        let text = "WWWWWW\nii";
        let left = measure_rich_text_std(&aligned(text, TextAlign::Left));
        for align in [TextAlign::Center, TextAlign::Right] {
            assert_eq!(measure_rich_text_std(&aligned(text, align)), left);
        }
        let slack = left.width - measure_rich_text_std(&aligned("ii", TextAlign::Left)).width;
        assert!(slack > 40.0, "fixture needs a visible slack, got {slack}");

        let (w, h, origin) = (200u32, 60u32, (20.0, 20.0));
        let rgba = |align| draw_to_rgba(&aligned(text, align), (w, h), origin);
        let (l, c, r) = (
            rgba(TextAlign::Left),
            rgba(TextAlign::Center),
            rgba(TextAlign::Right),
        );
        // Rows down to the first baseline hold only the widest line's ink.
        let first_line = |rgba: &[u8]| rgba[..(21 * w * 4) as usize].to_vec();
        assert!(first_line(&c) == first_line(&l) && first_line(&r) == first_line(&l));

        let second_line_x = |rgba: &[u8]| leftmost_ink(rgba, w, 24..h, 0).unwrap() as f32;
        let base = second_line_x(&l);
        for (rgba, expected) in [(&c, slack * 0.5), (&r, slack)] {
            let moved = second_line_x(rgba) - base;
            assert!(
                (moved - expected).abs() <= 1.0,
                "second line moved {moved} px, expected {expected}"
            );
        }
    }

    // A line's tab-column cells move with it: under Right alignment the short
    // line's first cell and its second cell shift by the same slack, so the
    // cell layout inside the line is preserved.
    #[test]
    fn tab_cells_move_with_their_aligned_line() {
        let text = "WWW\tXXX\ni\tX";
        let x_w = measure_rich_text_std(&aligned("X", TextAlign::Left)).width;
        let slack = 2.0 * x_w;
        let wide = measure_rich_text_std(&aligned("WWW", TextAlign::Left)).width;

        let (w, h, origin) = (200u32, 60u32, (10.0, 20.0));
        let l = draw_to_rgba(&aligned(text, TextAlign::Left), (w, h), origin);
        let r = draw_to_rgba(&aligned(text, TextAlign::Right), (w, h), origin);
        let rows = 24..h;
        let cut = (origin.0 + wide - 0.5) as u32;
        let first_cell = |rgba: &[u8]| leftmost_ink(rgba, w, rows.clone(), 0).unwrap() as f32;
        let second_cell =
            |rgba: &[u8], from: u32| leftmost_ink(rgba, w, rows.clone(), from).unwrap() as f32;
        let first_moved = first_cell(&r) - first_cell(&l);
        let second_moved = second_cell(&r, cut + slack as u32) - second_cell(&l, cut);
        for moved in [first_moved, second_moved] {
            assert!(
                (moved - slack).abs() <= 1.0,
                "cell moved {moved} px, expected the line slack {slack}"
            );
        }
    }

    // '\n' segments break lines: the envelope grows vertically, width is the
    // widest line, and drawing puts ink in two vertically separated bands.
    #[test]
    fn rich_text_newline_breaks_lines() {
        let mk = |s: &str| {
            RichText::new(
                rich_segments_from_text(s),
                Color::BLACK,
                16.0,
                String::new(),
            )
        };
        let one = measure_rich_text_std(&mk("abc"));
        let two = measure_rich_text_std(&mk("abc\nde"));
        assert!(
            two.height() > one.height() * 1.7,
            "second line must add a full line"
        );
        assert!(
            (two.width - one.width).abs() < 0.01,
            "width is the widest line (abc)"
        );

        let mut canvas = Canvas::new(60, 60).unwrap();
        draw_rich_text(
            &mut canvas,
            &mk("ab\nab"),
            (5.0, 18.0),
            FontPolicy::Standard,
        )
        .unwrap();
        let rgba = canvas.into_rgba();
        let row_has_ink = |y: u32| (0..60u32).any(|x| rgba[((y * 60 + x) * 4 + 3) as usize] > 0);
        // Ink near the first baseline, a gap is not guaranteed (descenders),
        // but there must be ink well below one line's extent too.
        assert!(row_has_ink(12), "first line ink");
        assert!((30..55).any(row_has_ink), "second line ink");
    }

    // A per-segment color override must draw ink in that color (glyph and
    // underline both), not the RichText-level default.
    #[test]
    fn rich_text_segment_color_override_inks_in_override_color() {
        let red = Color::new(1.0, 0.0, 0.0, 1.0);
        let mut segments = rich_segments_from_text("ll");
        segments[0].color = Some(red);
        segments[0].underline = true;
        let rt = // document default stays black
RichText::new(segments, Color::BLACK, 24.0, String::new());

        let mut canvas = Canvas::new(60, 40).unwrap();
        draw_rich_text(&mut canvas, &rt, (5.0, 30.0), FontPolicy::Standard).unwrap();
        let rgba = canvas.into_rgba();
        let red_ink = rgba
            .chunks_exact(4)
            .filter(|p| p[3] > 200 && p[0] > 150 && p[1] < 50 && p[2] < 50)
            .count();
        let black_ink = rgba
            .chunks_exact(4)
            .filter(|p| p[3] > 200 && p[0] < 50 && p[1] < 50 && p[2] < 50)
            .count();
        assert!(
            red_ink > 5,
            "override segment must ink red, got {red_ink} px"
        );
        assert!(
            black_ink > 5,
            "non-override segment keeps the default, got {black_ink} px"
        );
    }

    // A per-segment font_size override must change metrics: wider advance and
    // taller ascent than the same text at the document size.
    #[test]
    fn rich_text_segment_font_size_override_changes_metrics() {
        let mk = |override_first: bool| {
            let mut segments = rich_segments_from_text("AA");
            if override_first {
                segments[0].font_size = Some(36.0);
            }
            RichText::new(segments, Color::BLACK, 16.0, String::new())
        };
        let plain = measure_rich_text_std(&mk(false));
        let overridden = measure_rich_text_std(&mk(true));
        assert!(
            overridden.width > plain.width,
            "bigger segment must widen the line: {} !> {}",
            overridden.width,
            plain.width
        );
        assert!(
            overridden.ascent > plain.ascent,
            "bigger segment must raise the envelope: {} !> {}",
            overridden.ascent,
            plain.ascent
        );
    }

    // Superscript segments must lift the envelope above the base ascent and
    // rich drawing must produce ink too.
    #[test]
    fn rich_text_superscript_extends_envelope() {
        let plain = RichText::new(
            rich_segments_from_text("10"),
            Color::BLACK,
            18.0,
            String::new(),
        );
        let sup = // '³' maps to a superscript segment
RichText::new(rich_segments_from_text("10³"), Color::BLACK, 18.0, String::new());
        let m_plain = measure_rich_text_std(&plain);
        let m_sup = measure_rich_text_std(&sup);
        assert!(
            m_sup.ascent > m_plain.ascent,
            "superscript must raise the envelope"
        );

        let mut canvas = Canvas::new(80, 40).unwrap();
        draw_rich_text(&mut canvas, &sup, (5.0, 30.0), FontPolicy::Standard).unwrap();
        let rgba = canvas.into_rgba();
        assert!(rgba.chunks_exact(4).any(|p| p[3] > 0));
    }

    // `Greek` draws the Adobe Symbol letter of its Latin character, exactly as
    // a segment holding that letter; `Math` draws the character as given from
    // the bundled math face, its italic through the Mathematical Italic
    // alphabet.
    #[test]
    fn char_set_picks_the_drawn_character() {
        let with = |text: char, char_set: CharSet| {
            RichText::plain("", Color::BLACK, 20.0, "")
                .with_segments(vec![RichSegment::plain(text).with_char_set(char_set)])
        };
        let draw = |rt: &RichText| draw_to_rgba(rt, (40, 40), (5.0, 30.0));

        let greek = with('a', CharSet::Greek);
        let alpha = with('α', CharSet::Text);
        assert_eq!(draw(&greek), draw(&alpha));
        assert_eq!(measure_rich_text_std(&greek), measure_rich_text_std(&alpha));
        assert_ne!(draw(&greek), draw(&with('a', CharSet::Text)));

        let face = math_layout::math_text_glyph;
        for c in ['a', '∑', '≤', '∂'] {
            let math = with(c, CharSet::Math);
            let (font, glyph) = face(&math, &math.segments[0], c).expect("in the math face");
            assert_eq!(font.key, math_font::bundled_math_font().unwrap().key);
            assert_eq!(glyph, font.charmap().map(c), "math {c} draws as given");
            assert_ne!(draw(&math), draw(&with(c, CharSet::Text)));
        }
        let italic = RichSegment::plain('x')
            .with_char_set(CharSet::Math)
            .with_italic(true);
        let rt = with('x', CharSet::Math);
        let (font, glyph) = face(&rt, &italic, 'x').unwrap();
        assert_eq!(glyph, font.charmap().map('\u{1D465}'));
    }

    // The script layout the math `Scripts` node (#45) will reuse: these ratios
    // are the pixels every superscript and subscript has today, so a change
    // here is a pixel change for every chart with scripts.
    #[test]
    fn script_placement_pins_the_size_ratio_shifts_and_gap() {
        assert_eq!(SCRIPT_SIZE_RATIO, 0.65);
        assert_eq!(SUPERSCRIPT_SHIFT_RATIO, -0.5);
        assert_eq!(SUBSCRIPT_SHIFT_RATIO, 0.25);
        assert_eq!(SCRIPT_KERN_RATIO, 0.08);

        for base in [8.0f32, 12.0, 13.5, 20.0, 48.0] {
            assert_eq!(
                script_placement(ScriptPosition::Base, base),
                ScriptPlacement {
                    size: base,
                    shift: 0.0,
                    kern_before: 0.0,
                }
            );
            assert_eq!(
                script_placement(ScriptPosition::Superscript, base),
                ScriptPlacement {
                    size: base * 0.65,
                    shift: base * -0.5,
                    kern_before: base * 0.08,
                }
            );
            assert_eq!(
                script_placement(ScriptPosition::Subscript, base),
                ScriptPlacement {
                    size: base * 0.65,
                    shift: base * 0.25,
                    kern_before: base * 0.08,
                }
            );
        }
        let sup = script_placement(ScriptPosition::Superscript, 20.0);
        assert_eq!(sup.shift, -10.0);
        assert_eq!(sup.advance(7.0), sup.kern_before + 7.0);
        assert_eq!(script_placement(ScriptPosition::Subscript, 20.0).shift, 5.0);
        assert_eq!(
            script_placement(ScriptPosition::Base, 20.0).advance(7.0),
            7.0
        );

        let flags = |superscript: bool, subscript: bool| {
            DrawnChar::of(
                &RichSegment::plain('2')
                    .with_superscript(superscript)
                    .with_subscript(subscript),
            )
            .position
        };
        assert_eq!(flags(false, false), ScriptPosition::Base);
        assert_eq!(flags(true, false), ScriptPosition::Superscript);
        assert_eq!(flags(false, true), ScriptPosition::Subscript);
        assert_eq!(flags(true, true), ScriptPosition::Superscript);
    }

    // A rich-text line is laid out through `script_placement`: its measured
    // width is the base glyph advance plus the placement's advance of the
    // script glyph at the script size, and its ascent reaches the raised ink.
    #[test]
    fn rich_text_scripts_measure_through_the_script_placement() {
        let base = 20.0;
        let font = |ch| glyph_font(FontPolicy::Standard, "", false, false, ch).unwrap();
        for (text, position) in [
            ("x²", ScriptPosition::Superscript),
            ("x₂", ScriptPosition::Subscript),
        ] {
            let rt = RichText::plain(text, Color::BLACK, base, "");
            let m = measure_rich_text_std(&rt);
            let place = script_placement(position, base);
            let x = glyph_extents(font('x'), base, 'x');
            let two = glyph_extents(font('2'), place.size, '2');
            assert_eq!(m.width, x.advance + place.advance(two.advance), "{text}");
            assert_eq!(
                m.ascent,
                (-x.ink_top).max(-(place.shift + two.ink_top)),
                "{text}"
            );
            assert_eq!(
                m.descent,
                x.ink_bottom.max(place.shift + two.ink_bottom),
                "{text}"
            );
        }
    }

    /// OUTLINE_VERBS_MATCH_POINTS (#152): `glyph_outline` reads one point
    /// per `MoveTo` and `LineTo`, three per `CurveTo` and two per `QuadTo`
    /// from the scaled outline. For every glyph id of every bundled face
    /// (the four Liberation Sans styles, the four Dewdrop Pen styles, which
    /// are emboldened, and the math face), `.notdef` and one id past the face
    /// included, at a hinted and an unhinted size, those counts add up to
    /// the outline's points, and `glyph_outline` hands out one segment per
    /// verb.
    #[test]
    fn every_bundled_outline_has_the_points_its_verbs_read() {
        use swash::zeno::Verb;
        let faces = [
            embedded_font(false, false),
            embedded_font(true, false),
            embedded_font(false, true),
            embedded_font(true, true),
            handwritten_font(false, false),
            handwritten_font(true, false),
            handwritten_font(false, true),
            handwritten_font(true, true),
            math_font::bundled_math_font(),
        ]
        .map(Option::unwrap);
        for font in faces {
            let count = font.metrics(&[]).glyph_count;
            assert!(count > 1);
            for size in [11.0, HINT_MAX_SIZE_PX + 9.0] {
                let mut outlines = 0;
                for glyph in 0..=count {
                    let verbs = SCALE_CTX.with(|cx| {
                        let mut cx = cx.borrow_mut();
                        let mut scaler = cx
                            .builder(font)
                            .size(size)
                            .hint(font_hinting(font, size))
                            .build();
                        let mut outline = scaler.scale_outline(glyph)?;
                        let embolden = font_embolden(font, size);
                        if embolden > 0.0 {
                            outline.embolden(embolden, embolden);
                        }
                        let read: usize = outline
                            .verbs()
                            .iter()
                            .map(|verb| match verb {
                                Verb::MoveTo | Verb::LineTo => 1,
                                Verb::CurveTo => 3,
                                Verb::QuadTo => 2,
                                Verb::Close => 0,
                            })
                            .sum();
                        assert_eq!(read, outline.points().len(), "glyph {glyph} at {size}");
                        Some(outline.verbs().len())
                    });
                    let mut segments = 0;
                    let hint = font_hinting(font, size);
                    glyph_outline(font, glyph, size, hint, &mut |_| segments += 1);
                    assert_eq!(segments, verbs.unwrap_or(0), "glyph {glyph} at {size}");
                    outlines += usize::from(verbs.is_some());
                }
                assert!(outlines > 1, "a face with no outlines at {size}");
            }
        }
    }

    /// DOC_LAYOUT_SHAPE (#152): `layout_doc` gives every line one metric
    /// and at least one cell, and as many column starts as the widest line
    /// has cells, which `place_rich_text` and `measure_rich_text` index by.
    /// Inputs: no segments, a single character, lone and repeated line
    /// breaks, tabs with and without text, 1000 lines of varying tab counts
    /// and a math cell.
    #[test]
    fn a_document_layout_has_a_metric_and_a_cell_per_line_and_a_start_per_column() {
        let mut long = String::new();
        for line in 0..1000 {
            if line > 0 {
                long.push('\n');
            }
            for cell in 0..line % 7 {
                long.push_str(&format!("c{cell}\t"));
            }
            long.push_str("end");
        }
        let mut docs: Vec<RichText> = [
            "",
            "a",
            "\n",
            "\n\n",
            "a\tb\nc",
            "\t\t\n\t",
            "\t",
            long.as_str(),
        ]
        .iter()
        .map(|text| RichText::plain(text, Color::BLACK, 12.0, ""))
        .collect();
        docs.push(
            RichText::from_tex("x\t$\\frac{a}{b}$\n\t$y^2$", Color::BLACK, 12.0, "").unwrap(),
        );
        let mut empty = RichText::plain("x", Color::BLACK, 12.0, "");
        empty.segments.clear();
        docs.push(empty);
        let mut canvas = Canvas::new(64, 64).unwrap();
        for rt in &docs {
            for policy in [FontPolicy::Standard, FontPolicy::Handwritten] {
                let doc = layout_doc(rt, policy);
                assert!(!doc.line_cells.is_empty());
                assert_eq!(doc.line_metrics.len(), doc.line_cells.len());
                assert!(doc.line_cells.iter().all(|cells| !cells.is_empty()));
                let widest = doc.line_cells.iter().map(Vec::len).max().unwrap();
                assert_eq!(doc.col_starts.len(), widest);
                let lines = rt.segments.iter().filter(|s| s.text == '\n').count() + 1;
                assert_eq!(doc.line_cells.len(), lines);
                let m = measure_rich_text(rt, policy);
                assert!(m.width.is_finite() && m.height().is_finite());
                place_rich_text(&mut MeasureSink, rt, (0.0, 0.0), policy);
                draw_rich_text(&mut canvas, rt, (2.0, 20.0), policy).unwrap();
            }
        }
    }
}

/// Quadratic and cubic outline pieces are flattened into this many
/// straight segments each: at a 64 px letter the chord of a piece's arc
/// stays well under a tenth of a pixel from it.
#[cfg(all(feature = "bar", feature = "sequence"))]
const LETTER_CURVE_STEPS: usize = 8;

/// The outline of `ch` in the bundled bold sans face (#671, #672),
/// flattened to straight segments: each passed to `sink` as
/// `[x0, y0, x1, y1]` in the letter's ink box mapped to `0..=1` on both
/// axes, y up. Returns the segment count and the ink box's aspect
/// (width / height), or `None` when the face has no outline for `ch`.
/// Nothing is kept: a caller that sizes a buffer first calls it with a sink
/// that only counts, then again to write.
#[cfg(all(feature = "bar", feature = "sequence"))]
pub(crate) fn letter_outline(ch: char, sink: &mut dyn FnMut([f32; 4])) -> Option<(usize, f32)> {
    use swash::zeno::Verb;
    let font = embedded_font(true, false)?;
    let glyph = font.charmap().map(ch);
    if glyph == 0 {
        return None;
    }
    SCALE_CTX.with(|cx| {
        let mut cx = cx.borrow_mut();
        let mut scaler = cx.builder(font).size(1000.0).hint(false).build();
        let outline = scaler.scale_outline(glyph)?;
        let b = outline.bounds();
        let (w, h) = (b.max.x - b.min.x, b.max.y - b.min.y);
        if !(w > 0.0 && h > 0.0) {
            return None;
        }
        let unit = |p: swash::zeno::Point| [(p.x - b.min.x) / w, (p.y - b.min.y) / h];
        let points = outline.points();
        let mut count = 0usize;
        let mut emit = |a: [f32; 2], c: [f32; 2]| {
            if a != c {
                sink([a[0], a[1], c[0], c[1]]);
                count += 1;
            }
        };
        let (mut at, mut start) = ([0.0f32; 2], [0.0f32; 2]);
        let mut next = 0usize;
        for verb in outline.verbs() {
            match verb {
                Verb::MoveTo => {
                    if at != start {
                        emit(at, start);
                    }
                    at = unit(*points.get(next)?);
                    start = at;
                    next += 1;
                }
                Verb::LineTo => {
                    let p = unit(*points.get(next)?);
                    emit(at, p);
                    at = p;
                    next += 1;
                }
                Verb::QuadTo => {
                    let (c, p) = (unit(*points.get(next)?), unit(*points.get(next + 1)?));
                    let mut prev = at;
                    for step in 1..=LETTER_CURVE_STEPS {
                        let t = step as f32 / LETTER_CURVE_STEPS as f32;
                        let u = 1.0 - t;
                        let q = [
                            u * u * at[0] + 2.0 * u * t * c[0] + t * t * p[0],
                            u * u * at[1] + 2.0 * u * t * c[1] + t * t * p[1],
                        ];
                        emit(prev, q);
                        prev = q;
                    }
                    at = p;
                    next += 2;
                }
                Verb::CurveTo => {
                    let (c0, c1, p) = (
                        unit(*points.get(next)?),
                        unit(*points.get(next + 1)?),
                        unit(*points.get(next + 2)?),
                    );
                    let mut prev = at;
                    for step in 1..=LETTER_CURVE_STEPS {
                        let t = step as f32 / LETTER_CURVE_STEPS as f32;
                        let u = 1.0 - t;
                        let q = [
                            u * u * u * at[0]
                                + 3.0 * u * u * t * c0[0]
                                + 3.0 * u * t * t * c1[0]
                                + t * t * t * p[0],
                            u * u * u * at[1]
                                + 3.0 * u * u * t * c0[1]
                                + 3.0 * u * t * t * c1[1]
                                + t * t * t * p[1],
                        ];
                        emit(prev, q);
                        prev = q;
                    }
                    at = p;
                    next += 3;
                }
                Verb::Close => {
                    emit(at, start);
                    at = start;
                }
            }
        }
        emit(at, start);
        Some((count, w / h))
    })
}
