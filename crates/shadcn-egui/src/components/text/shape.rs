//! Glyph advances as Chrome sets them (conformance 3.4). Chrome shapes text
//! with HarfBuzz: each glyph advances by its width at the face's variation
//! location (the `wght` the theme sets, `opsz` at the font size, as
//! `font-optical-sizing: auto` does), plus the pair kerning of the face's
//! GPOS `kern` feature. egui 0.37 shapes with harfrust at the section's
//! coordinates, but rounds neither as FreeType nor as HarfBuzz do, and
//! kerns, ligates and draws contextual alternates within a section, which
//! the crate's one-char sections keep from happening (one glyph per char).
//! [`advances`] measures a job as Chrome does; the text path moves egui's
//! glyphs there and breaks lines on these widths.

use crate::components::shared::{with_viewport_state, PerViewport};
use egui::epaint::text::ByteRangeExt as _;
use egui::text::{LayoutJob, TextFormat};
use egui::FontData;
use skrifa::instance::{Location, Size};
use skrifa::raw::tables::gpos::{PairPos, PositionLookup, PositionSubtables, ValueRecord};
use skrifa::raw::tables::layout::DeviceOrVariationIndex;
use skrifa::raw::tables::variations::{DeltaSetIndex, ItemVariationStore};
use skrifa::raw::types::{F2Dot14, FWord};
use skrifa::raw::{FontRef, TableProvider};
use skrifa::{GlyphId, MetadataProvider, Tag};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// Per char of a job's text: Chrome's advance in points (letter spacing
/// included), the kerning between the char before and it (0 at a
/// paragraph start, next to a char the face lacks and where the section
/// changes the face, its location, size or letter spacing), and egui's own
/// advance. A `\n` has 0 for all of them. `fixed` and `fixed_kern` hold
/// the advance (without letter spacing) and the kerning as Chrome holds
/// them on the device: HarfBuzz positions, 1/65536 device px; `spacing`
/// is the letter spacing in device px. A default ignorable char (a soft
/// hyphen, a zero-width space, ...) has 0 for all of them, and the
/// kerning reaches across it, as HarfBuzz hides it; so for a combining
/// mark ([`is_mark`]), and the char before it then has egui's advance of
/// the whole cluster. `hyphen` holds, for a
/// soft hyphen, the hyphen Blink draws where it ends a line (U+2010 where
/// the face has it, else `-`, as `HyphenString` picks) and its advance in
/// HarfBuzz positions; `None` for every other char. `space` is Chrome's
/// advance of a space in the first section, in points.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Advances {
    pub chrome: Vec<f32>,
    pub kern: Vec<f32>,
    pub egui: Vec<f32>,
    pub fixed: Vec<i32>,
    pub fixed_kern: Vec<i32>,
    pub spacing: Vec<f32>,
    pub hyphen: Vec<Option<(char, i32)>>,
    pub space: f32,
}

/// Unicode's `Default_Ignorable_Code_Point`: chars a shaper draws as
/// nothing.
pub(super) fn ignorable(c: char) -> bool {
    matches!(
        c,
        '\u{AD}'
            | '\u{34F}'
            | '\u{61C}'
            | '\u{115F}'..='\u{1160}'
            | '\u{17B4}'..='\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF0}'..='\u{FFF8}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

/// A combining mark that is no default ignorable (the line breaker's
/// `CM` blocks): it belongs to the char before it. HarfBuzz zeroes its
/// advance (`ZERO_WIDTH_MARKS_BY_GDEF_LATE`), its kerning lookups skip it
/// (`IgnoreMarks`) and Blink spaces letters per cluster, so the mark has 0
/// for all of them; the text path shapes it with its base.
pub(super) fn is_mark(c: char) -> bool {
    matches!(
        c,
        '\u{300}'..='\u{34E}'
            | '\u{350}'..='\u{36F}'
            | '\u{1AB0}'..='\u{1ACE}'
            | '\u{1DC0}'..='\u{1DFF}'
            | '\u{20D0}'..='\u{20F0}'
            | '\u{FE20}'..='\u{FE2F}'
            | '\u{302A}'..='\u{302F}'
            | '\u{3099}'
            | '\u{309A}'
    )
}

/// Whether `c` joins the cluster of `before`, the char before it in the
/// same section: a mark after a char that is neither a `\n` nor drawn as
/// nothing.
pub(super) fn attaches(before: Option<char>, c: char) -> bool {
    is_mark(c) && before.is_some_and(|b| b != '\n' && !ignorable(b))
}

/// One device px in HarfBuzz positions (16.16 fixed point).
pub(super) const FIXED_ONE: f32 = 65536.0; // behaviour-ok: hb_position_t is 16.16
/// One px in FreeType's 26.6 sizes.
const FT_PX: f32 = 64.0; // behaviour-ok: FreeType's 26.6 fixed point
/// HarfBuzz positions per Blink `LayoutUnit` (1/64 px).
const FIXED_PER_LAYOUT_UNIT: i64 = 1024; // behaviour-ok: 65536 / 64
/// Blink `LayoutUnit`s per px.
const LAYOUT_UNITS: f32 = 64.0; // behaviour-ok: LayoutUnit::kFixedPointDenominator

/// `v` device px in HarfBuzz positions, rounded.
pub(super) fn to_fixed(v: f32) -> i64 {
    (f64::from(v) * f64::from(FIXED_ONE)).round() as i64
}

/// A position `x` in HarfBuzz units rounded up to a `LayoutUnit`
/// (`ToCeil<LayoutUnit>`), in device px.
pub(super) fn ceil_to_layout_unit(x: i64) -> f32 {
    (x + FIXED_PER_LAYOUT_UNIT - 1).div_euclid(FIXED_PER_LAYOUT_UNIT) as f32 / LAYOUT_UNITS
}

/// Chrome's scale of one face at one device font size: FreeType's for the
/// advances (Skia's linear advances on Linux), HarfBuzz's for the GPOS
/// values (Blink sets the HarfBuzz scale to the size in 16.16).
#[derive(Clone, Copy, Debug)]
struct FixedScale {
    /// FreeType's `x_scale`: font units to 26.6 px, in 16.16.
    ft: i64,
    /// HarfBuzz's `x_scale` and its `x_mult` (`(x_scale << 16) / upem`).
    hb: i64,
    hb_mult: i64,
    upem: i64,
}

impl FixedScale {
    fn new(size_px: f32, upem: f32) -> Self {
        let upem = upem as i64;
        // `FT_Set_Char_Size` takes the size in 26.6 (Skia truncates);
        // `FT_DivFix` rounds.
        let size_26_6 = (size_px * FT_PX) as i64;
        let hb = (size_px * FIXED_ONE) as i64;
        Self {
            ft: (size_26_6 * 65536 + upem / 2) / upem,
            hb,
            hb_mult: (hb << 16) / upem,
            upem,
        }
    }

    /// An advance of `units` (variations applied) as FreeType's linear
    /// advance: the units rounded, then `FT_MulDiv(units, x_scale, 64)`.
    fn advance(self, units: f32) -> i32 {
        let units = units.round() as i64;
        let v = units * self.ft;
        ((v.abs() + 32) / 64 * v.signum()) as i32
    }

    /// A GPOS x advance of `base` units plus a variation `delta` as
    /// HarfBuzz scales them: `em_scale_x` and `em_scalef_x`.
    fn gpos(self, base: i16, delta: f32) -> i32 {
        let base = (i64::from(base) * self.hb_mult + 32768) >> 16;
        let delta = (delta * self.hb as f32 / self.upem as f32).round() as i64;
        (base + delta) as i32
    }
}

/// Per section of `job`: the first face of its family in the context's
/// font definitions, all under one lock.
pub(super) fn section_faces(ctx: &egui::Context, job: &LayoutJob) -> Vec<Option<Arc<FontData>>> {
    ctx.fonts(|f| {
        let defs = f.definitions();
        job.sections
            .iter()
            .map(|s| {
                let key = defs.families.get(&s.format.font_id.family)?.first()?;
                defs.font_data.get(key).cloned()
            })
            .collect()
    })
}

/// Whether egui must be told the optical size: `data` has an `opsz` axis
/// and neither the face's tweak nor `coords` set it. Chrome then draws at
/// `opsz` = the font size (`font-optical-sizing: auto`); egui draws the
/// outlines at the tweak's and the section's coordinates only.
pub(super) fn needs_opsz(data: &FontData, coords: &[(Tag, f32)]) -> bool {
    let opsz = Tag::new(b"opsz");
    let set = data.tweak.coords.as_ref().iter().chain(coords);
    if set.into_iter().any(|(t, _)| *t == opsz) {
        return false;
    }
    FontRef::from_index((*data.font).as_ref(), data.index)
        .is_ok_and(|f| f.axes().iter().any(|a| a.tag() == opsz))
}

/// The format egui draws one char of a section in: no letter spacing (the
/// pens hold it) and, where [`needs_opsz`], `opsz` at the font size.
pub(super) fn drawn_format(format: &TextFormat, data: Option<&FontData>) -> TextFormat {
    let mut f = format.clone();
    f.extra_letter_spacing = 0.0;
    if data.is_some_and(|d| needs_opsz(d, format.coords.as_ref())) {
        f.coords.push(b"opsz", f.font_id.size);
    }
    f
}

/// egui's advance of `text` (a char or a cluster) drawn alone in
/// `format`, in points: what egui's layout adds to its pen for it, at the
/// format's coordinates. A char no installed face has gets the advance of
/// the box egui draws.
fn egui_advance(f: &mut egui::epaint::text::FontsView<'_>, format: &TextFormat, text: &str) -> f32 {
    let galley = f.layout_job(LayoutJob::single_section(text.to_owned(), format.clone()));
    galley
        .rows
        .first()
        .map_or(0.0, |r| r.row.glyphs.iter().map(|g| g.advance_width).sum())
}

/// One face, ready to measure: its tables at the location Chrome uses,
/// and its scale at the device font size.
struct Face<'a> {
    font: FontRef<'a>,
    location: Location,
    scale: FixedScale,
    charmap: skrifa::charmap::Charmap<'a>,
    store: Option<ItemVariationStore<'a>>,
    kern: Vec<PositionLookup<'a>>,
}

impl<'a> Face<'a> {
    /// `data` at the font size `size` (points) on a `ppp` device.
    fn new(data: &'a FontData, coords: &[(Tag, f32)], size: f32, ppp: f32) -> Option<Self> {
        let font = FontRef::from_index((*data.font).as_ref(), data.index).ok()?;
        let axes = font.axes();
        let opsz = Tag::new(b"opsz");
        // The theme's coordinates (`wght`), then the section's; `opsz`
        // follows the font size unless one of them sets it.
        let mut settings: Vec<(Tag, f32)> = data.tweak.coords.as_ref().to_vec();
        settings.extend_from_slice(coords);
        if !settings.iter().any(|(t, _)| *t == opsz) {
            settings.insert(0, (opsz, size));
        }
        let location = axes.location(settings.iter().copied());
        let upem = f32::from(font.head().ok()?.units_per_em());
        Some(Self {
            kern: kern_lookups(&font).unwrap_or_default(),
            store: font
                .gdef()
                .ok()
                .and_then(|g| g.item_var_store())
                .and_then(Result::ok),
            charmap: font.charmap(),
            scale: FixedScale::new(size * ppp, upem),
            font,
            location,
        })
    }

    /// The glyph Chrome draws for `c` (none for whitespace other than a
    /// space, and none the face lacks) and its advance.
    fn glyph(&self, c: char) -> Option<(GlyphId, Option<i32>)> {
        let glyph = (c == ' ' || !c.is_whitespace())
            .then(|| self.charmap.map(c))
            .flatten()
            .filter(|g| *g != GlyphId::NOTDEF)?;
        let units = self
            .font
            .glyph_metrics(Size::unscaled(), &self.location)
            .advance_width(glyph);
        Some((glyph, units.map(|u| self.scale.advance(u))))
    }

    /// The pair kerning of `a` followed by `b`, in HarfBuzz positions:
    /// every `kern` lookup in order, each applying its first subtable that
    /// covers the pair, as HarfBuzz does.
    fn kerning(&self, a: GlyphId, b: GlyphId) -> i32 {
        let deltas = Deltas {
            store: self.store.clone(),
            coords: self.location.coords(),
        };
        let mut total = 0;
        for lookup in &self.kern {
            let Ok(PositionSubtables::Pair(subtables)) = lookup.subtables() else {
                continue;
            };
            for sub in subtables.iter().flatten() {
                if let Some((base, delta)) = pair_value(&sub, a, b, &deltas) {
                    total += self.scale.gpos(base, delta);
                    break;
                }
            }
        }
        total
    }
}

/// A face's variation deltas at its location: GDEF's item variation
/// store and the normalized coordinates.
struct Deltas<'a> {
    store: Option<ItemVariationStore<'a>>,
    coords: &'a [F2Dot14],
}

impl Deltas<'_> {
    /// The x advance of `record` (its offsets relative to `data`) in units
    /// and its variation delta, unrounded as HarfBuzz sums it: read-fonts
    /// rounds the delta of `ValueRecord::value` to whole units.
    fn x_advance(&self, record: &ValueRecord) -> (i16, f32) {
        let base = record.x_advance().unwrap_or_default();
        let delta = match (record.x_advance_device(), &self.store) {
            (Some(Ok(DeviceOrVariationIndex::VariationIndex(v))), Some(store)) => store
                .compute_delta(
                    DeltaSetIndex {
                        outer: v.delta_set_outer_index(),
                        inner: v.delta_set_inner_index(),
                    },
                    self.coords,
                )
                .map_or(0.0, |d| FWord::new(0).apply_delta(d)),
            _ => 0.0,
        };
        (base, delta)
    }
}

/// The x advance adjustment of the first glyph for the pair `a`, `b` in
/// one pair subtable, in units and its variation delta, `None` where the
/// subtable does not apply. A format 1 pair set is sorted by its second
/// glyph and searched by bisection, as HarfBuzz does.
fn pair_value(sub: &PairPos, a: GlyphId, b: GlyphId, deltas: &Deltas) -> Option<(i16, f32)> {
    match sub {
        PairPos::Format1(t) => {
            let index = t.coverage().ok()?.get(a)?;
            let set = t.pair_sets().get(usize::try_from(index).ok()?).ok()?;
            let records = set.pair_value_records();
            let (mut lo, mut hi) = (0, records.len());
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let record = records.get(mid).ok()?;
                match GlyphId::from(record.second_glyph())
                    .to_u32()
                    .cmp(&b.to_u32())
                {
                    std::cmp::Ordering::Less => lo = mid + 1,
                    std::cmp::Ordering::Greater => hi = mid,
                    std::cmp::Ordering::Equal => {
                        return Some(deltas.x_advance(record.value_record1()));
                    }
                }
            }
            None
        }
        PairPos::Format2(t) => {
            t.coverage().ok()?.get(a)?;
            let c1 = t.class_def1().ok()?.get(a);
            let c2 = t.class_def2().ok()?.get(b);
            // Through the record, not `PairPosFormat2::values`: read-fonts
            // 0.37 resolves the device offsets there one level too deep, so
            // a variable font's kerning keeps its default-instance value.
            let class1 = t.class1_records().get(usize::try_from(c1).ok()?).ok()?;
            let record = class1
                .class2_records()
                .get(usize::try_from(c2).ok()?)
                .ok()?;
            Some(deltas.x_advance(record.value_record1()))
        }
        // The 24-bit glyph id formats (OpenType's "beyond 64k" proposal):
        // HarfBuzz reads them only in an experimental build, which Chrome
        // does not ship.
        PairPos::Format3(_) | PairPos::Format4(_) => None,
    }
}

/// The lookups of the GPOS `kern` feature for Latin text (the `latn`
/// script, else `DFLT`; its default language), in lookup order.
fn kern_lookups<'a>(font: &FontRef<'a>) -> Option<Vec<PositionLookup<'a>>> {
    let gpos = font.gpos().ok()?;
    let scripts = gpos.script_list().ok()?;
    let script = [Tag::new(b"latn"), Tag::new(b"DFLT")]
        .into_iter()
        .find_map(|tag| {
            scripts
                .script_records()
                .iter()
                .find(|r| r.script_tag() == tag)
        })?
        .script(scripts.offset_data())
        .ok()?;
    let lang = script.default_lang_sys()?.ok()?;
    let features = gpos.feature_list().ok()?;
    let mut indices: Vec<u16> = Vec::new();
    for i in lang.feature_indices() {
        let record = features.feature_records().get(usize::from(i.get()))?;
        if record.feature_tag() == Tag::new(b"kern") {
            let feature = record.feature(features.offset_data()).ok()?;
            indices.extend(feature.lookup_list_indices().iter().map(|l| l.get()));
        }
    }
    indices.sort_unstable();
    indices.dedup();
    let lookups = gpos.lookup_list().ok()?.lookups();
    Some(
        indices
            .into_iter()
            .filter_map(|i| lookups.get(usize::from(i)).ok())
            .collect(),
    )
}

/// What [`advances`] measured of one face at one location, font size and
/// scale: per char its glyph and advance, per glyph pair its kerning
/// (HarfBuzz positions). The next job in that face, the same text at a
/// new width too, parses the face's tables only for what is not here yet.
#[derive(Default)]
struct Measures {
    chars: HashMap<char, CharMeasure, BuildMix>,
    pairs: HashMap<(GlyphId, GlyphId), i32, BuildMix>,
}

/// One char in one face: the glyph Chrome draws and its advance (`None`
/// where the face lacks it), and egui's advance where the face has the
/// glyph (egui then takes it from this face too; a char the face lacks
/// comes from a fallback face, which the key does not name).
#[derive(Clone, Copy)]
struct CharMeasure {
    glyph: Option<(GlyphId, Option<i32>)>,
    egui: Option<f32>,
}

/// The hasher of [`Measures`]: its keys are a char or two glyph ids, which
/// a multiply-rotate mix spreads well enough at a fraction of SipHash's
/// cost (a text measures every char and pair through these maps).
type BuildMix = std::hash::BuildHasherDefault<Mix>;

#[derive(Default)]
struct Mix(u64);

impl std::hash::Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(u64::from(*b));
        }
    }

    fn write_u32(&mut self, v: u32) {
        self.write_u64(u64::from(v));
    }

    fn write_u64(&mut self, v: u64) {
        // The odd multiplier of FxHash (rustc's hasher).
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

/// A [`MeasureCache`] key: the face data's address (the entry keeps the
/// data, so no other face takes the address while the entry lives), the
/// section's variation coordinates, its font size and the device pixels
/// per point.
type MeasureKey = (usize, Vec<(Tag, u32)>, u32, u32);

/// A [`MeasureCache`] entry: the face data, its [`Measures`] and the
/// frame it was last used.
type MeasureEntry = (Arc<FontData>, Arc<Mutex<Measures>>, u64);

/// Per viewport, the [`Measures`] of the faces jobs used in its frame and
/// the one before. A viewport new to a face takes the entry another
/// viewport holds.
#[derive(Clone, Default)]
struct MeasureCache {
    entries: HashMap<MeasureKey, MeasureEntry>,
}

fn measures_id() -> egui::Id {
    egui::Id::unique("shadcn_egui::text::measures")
}

/// [`Measures`] entries made so far, for the tests.
#[cfg(test)]
pub(crate) fn measure_builds(ctx: &egui::Context) -> u64 {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<PerViewport<MeasureCache>>(measures_id())
            .builds
    })
}

/// Viewports with a state in the [`Measures`] cache, for the tests.
#[cfg(test)]
pub(crate) fn measure_viewports(ctx: &egui::Context) -> usize {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<PerViewport<MeasureCache>>(measures_id())
            .len()
    })
}

/// Per section of `job` with face data in `faces`: its [`Measures`], all
/// under one lock.
fn measures(
    ctx: &egui::Context,
    job: &LayoutJob,
    faces: &[Option<Arc<FontData>>],
) -> Vec<Option<Arc<Mutex<Measures>>>> {
    let ppp = ctx.pixels_per_point();
    let viewport = ctx.viewport_id();
    let frame = ctx.cumulative_frame_nr();
    let id = measures_id();
    with_viewport_state(
        ctx,
        id,
        viewport,
        frame,
        |all: &mut PerViewport<MeasureCache>, closed| {
            // Made at the first use of a face in any viewport.
            let mut builds = 0;
            let mut found = Vec::new();
            for (s, data) in job.sections.iter().zip(faces) {
                let Some(data) = data.as_ref() else {
                    found.push(None);
                    continue;
                };
                let coords = s.format.coords.as_ref();
                let key: MeasureKey = (
                    Arc::as_ptr(data) as usize,
                    coords.iter().map(|(t, v)| (*t, v.to_bits())).collect(),
                    s.format.font_id.size.to_bits(),
                    ppp.to_bits(),
                );
                let shared = all
                    .get(viewport)
                    .is_none_or(|c| !c.entries.contains_key(&key))
                    .then(|| {
                        all.others(viewport)
                            .find_map(|c| c.entries.get(&key))
                            .cloned()
                    })
                    .flatten();
                found.push(Some((key, data, shared)));
            }
            let cache = all.at(closed, viewport, frame, |c, _| {
                c.entries.retain(|_, e| e.2 + 1 >= frame);
            });
            let out = found
                .into_iter()
                .map(|f| {
                    let (key, data, shared) = f?;
                    let e = cache.entries.entry(key).or_insert_with(|| {
                        shared.unwrap_or_else(|| {
                            builds += 1;
                            (data.clone(), Arc::default(), frame)
                        })
                    });
                    e.2 = frame;
                    Some(e.1.clone())
                })
                .collect();
            all.builds += builds;
            out
        },
    )
}

fn lock(m: &Mutex<Measures>) -> std::sync::MutexGuard<'_, Measures> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `job` measured as Chrome measures it, per char of its text; `faces`
/// holds each section's face data ([`section_faces`]). A section whose
/// family has no face data, and a char its first face lacks, keep egui's
/// advance.
pub(super) fn advances(
    ctx: &egui::Context,
    job: &LayoutJob,
    faces: &[Option<Arc<FontData>>],
) -> Advances {
    let mut out = Advances::default();
    let ppp = ctx.pixels_per_point();
    let measures = measures(ctx, job, faces);
    let handle = |si: usize| measures.get(si).and_then(Option::as_deref);
    // Per section: each char's measure as far as the cache knows it; the
    // face's tables are parsed only for what it lacks.
    let mut known: Vec<Vec<CharMeasure>> = Vec::with_capacity(job.sections.len());
    for (si, section) in job.sections.iter().enumerate() {
        let text = &job.text[section.byte_range.as_usize()];
        let data = faces.get(si).and_then(Option::as_deref);
        let format = &section.format;
        let face = OnceCell::new();
        let face = || {
            face.get_or_init(|| {
                data.and_then(|d| Face::new(d, format.coords.as_ref(), format.font_id.size, ppp))
            })
            .as_ref()
        };
        let mut m = handle(si).map(lock);
        let mut measure = |c: char| match m.as_deref_mut() {
            Some(m) => *m.chars.entry(c).or_insert_with(|| CharMeasure {
                glyph: face().and_then(|f| f.glyph(c)),
                egui: None,
            }),
            None => CharMeasure {
                glyph: None,
                egui: None,
            },
        };
        let mut row: Vec<CharMeasure> = text
            .chars()
            .map(|c| {
                if c == '\n' || ignorable(c) {
                    CharMeasure {
                        glyph: None,
                        egui: Some(0.0),
                    }
                } else {
                    measure(c)
                }
            })
            .collect();
        // A soft hyphen's hyphen: U+2010, else `-`, in the char after the
        // section's text.
        if text.contains('\u{AD}') {
            row.push(measure('\u{2010}'));
            row.push(measure('-'));
        }
        known.push(row);
    }
    // egui's advances the cache lacks, under one lock; `asked` marks them.
    let asked: Vec<Vec<bool>> = ctx.fonts_mut(|f| {
        let hyphens = ['\u{2010}', '-'];
        job.sections
            .iter()
            .enumerate()
            .zip(&mut known)
            .map(|((si, section), row)| {
                let text = &job.text[section.byte_range.as_usize()];
                let data = faces.get(si).and_then(Option::as_deref);
                let format = OnceCell::new();
                text.chars()
                    .chain(hyphens)
                    .zip(row.iter_mut())
                    .map(|(c, m)| {
                        let ask = m.egui.is_none();
                        if ask {
                            let format = format.get_or_init(|| drawn_format(&section.format, data));
                            m.egui = Some(egui_advance(f, format, c.encode_utf8(&mut [0; 4])));
                        }
                        ask
                    })
                    .collect()
            })
            .collect()
    });
    // The glyph before, where it is in this paragraph and in the same face,
    // location, size and letter spacing: Blink shapes such sections
    // together, so a colour change inside a word keeps its kerning.
    let mut before: Option<GlyphId> = None;
    let mut run: Option<(*const Mutex<Measures>, u32)> = None;
    // The index of each mark that joins the cluster before it.
    let mut clusters: Vec<usize> = Vec::new();
    for (si, ((section, row), asked)) in job.sections.iter().zip(&known).zip(&asked).enumerate() {
        let format = &section.format;
        let text = &job.text[section.byte_range.as_usize()];
        let n = text.chars().count();
        let data = faces.get(si).and_then(Option::as_deref);
        let face = OnceCell::new();
        let face = || {
            face.get_or_init(|| {
                data.and_then(|d| Face::new(d, format.coords.as_ref(), format.font_id.size, ppp))
            })
            .as_ref()
        };
        let mut m = handle(si).map(lock);
        if let Some(m) = m.as_deref_mut() {
            for ((c, k), _) in text.chars().zip(row).zip(asked).filter(|(_, a)| **a) {
                if let (Some(_), Some(e)) = (k.glyph, m.chars.get_mut(&c)) {
                    e.egui = k.egui;
                }
            }
        }
        let fixed_of = |k: &CharMeasure| k.glyph?.1;
        let hyphen = row.get(n..).filter(|h| h.len() == 2).map(|h| {
            fixed_of(&h[0]).map_or_else(
                || {
                    let w = fixed_of(&h[1]).unwrap_or_else(|| {
                        (h[1].egui.unwrap_or_default() * ppp * FIXED_ONE).round() as i32
                    });
                    ('-', w)
                },
                |w| ('\u{2010}', w),
            )
        });
        // Blink's line estimate takes the primary font's space advance.
        if si == 0 {
            out.space = face()
                .and_then(|f| f.glyph(' ')?.1)
                .map_or(0.0, |w| w as f32 / FIXED_ONE / ppp);
        }
        let this = handle(si).map(|m| (m as *const _, format.extra_letter_spacing.to_bits()));
        if this.is_none() || this != run {
            before = None;
        }
        run = this;
        let mut last = None;
        for (c, k) in text.chars().zip(row) {
            let egui_adv = k.egui.unwrap_or_default();
            let mark = attaches(last.replace(c), c);
            if c == '\n' || ignorable(c) || mark {
                out.chrome.push(0.0);
                out.kern.push(0.0);
                out.egui.push(0.0);
                out.fixed.push(0);
                out.fixed_kern.push(0);
                out.spacing.push(0.0);
                out.hyphen.push(if c == '\u{AD}' { hyphen } else { None });
                if c == '\n' {
                    before = None;
                }
                if mark {
                    clusters.push(out.chrome.len() - 1);
                }
                continue;
            }
            let glyph = k.glyph.map(|g| g.0);
            let fixed = fixed_of(k).unwrap_or_else(|| (egui_adv * ppp * FIXED_ONE).round() as i32);
            let kern = match (m.as_deref_mut(), before, glyph) {
                (Some(m), Some(a), Some(b)) => *m
                    .pairs
                    .entry((a, b))
                    .or_insert_with(|| face().map_or(0, |f| f.kerning(a, b))),
                _ => 0,
            };
            out.chrome
                .push(fixed as f32 / FIXED_ONE / ppp + format.extra_letter_spacing);
            out.kern.push(kern as f32 / FIXED_ONE / ppp);
            out.egui.push(egui_adv);
            out.fixed.push(fixed);
            out.fixed_kern.push(kern);
            out.spacing.push(format.extra_letter_spacing * ppp);
            out.hyphen.push(None);
            before = glyph;
        }
    }
    // A cluster's base has egui's advance of the whole cluster: egui
    // shapes it in one section (it may compose a precomposed glyph).
    if !clusters.is_empty() {
        let chars: Vec<char> = job.text.chars().collect();
        let mut section_at = Vec::with_capacity(chars.len());
        for (si, s) in job.sections.iter().enumerate() {
            let n = job.text[s.byte_range.as_usize()].chars().count();
            section_at.extend(std::iter::repeat_n(si, n));
        }
        // Each base and the end of its marks.
        let mut bases: Vec<(usize, usize)> = Vec::new();
        for m in clusters {
            match bases.last_mut() {
                Some((_, end)) if *end == m => *end = m + 1,
                _ => bases.push((m - 1, m + 1)),
            }
        }
        ctx.fonts_mut(|f| {
            for (b, end) in bases {
                let si = section_at[b];
                let data = faces.get(si).and_then(Option::as_deref);
                let format = drawn_format(&job.sections[si].format, data);
                let text: String = chars[b..end].iter().collect();
                out.egui[b] = egui_advance(f, &format, &text);
            }
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advances_and_kerning_round_as_freetype_and_harfbuzz() {
        // 14 px on 1000 units: FreeType's x_scale is 896 * 65536 / 1000
        // rounded = 58720; 600 units advance 600 * 58720 / 64 = 550500,
        // a hair under the exact 8.4 px (550502.4).
        let s = FixedScale::new(14.0, 1000.0);
        assert_eq!(s.advance(600.0), 550_500);
        // A fractional advance (a variation) rounds to whole units first.
        assert_eq!(s.advance(599.6), 550_500);
        // HarfBuzz: x_mult = (14 * 65536 << 16) / 1000; -50 units scale
        // to -45875.2, rounded half up to -45875.
        assert_eq!(s.gpos(-50, 0.0), -45_875);
        assert_eq!(ceil_to_layout_unit(550_500), 538.0 / 64.0);
        assert_eq!(ceil_to_layout_unit(-1), 0.0);
    }
}
