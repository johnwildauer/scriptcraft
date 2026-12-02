//! Complete-face PDF font encoding shared by packaged and later approved host
//! faces. Packaged Courier Prime is byte-compared against compile-time bundled
//! programs before the generic CID/GID encoder is called.

use crate::{
    pdf_document::{PdfDocumentWriter, PdfObjectId},
    pdf_font_policy::valid_postscript_name,
    ExportError, PdfResolvedFaceBytes,
};
use scriptcraft_model::typography::{
    FaceStyle, LeadingResolverKind, ResolvedDecorationMetrics, ResolvedFaceMetrics,
    ResolvedFontSourceKind, MAX_METRIC_UNITS,
};
use std::collections::{BTreeMap, BTreeSet};
use ttf_parser::{Face, GlyphId, RawFace};

pub(crate) const MAX_PDF_FONT_RESOURCES: usize = 268;
pub(crate) const MAX_PDF_CIDS_PER_FACE: usize = 4_096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FontProgramKind {
    TrueType,
    Cff,
}

const COURIER_PRIME_FACES: [&[u8]; 4] = [
    include_bytes!("../../../fonts/CourierPrime/Courier Prime.ttf"),
    include_bytes!("../../../fonts/CourierPrime/Courier Prime Bold.ttf"),
    include_bytes!("../../../fonts/CourierPrime/Courier Prime Italic.ttf"),
    include_bytes!("../../../fonts/CourierPrime/Courier Prime Bold Italic.ttf"),
];

/// All data required to emit one complete composite font. It owns no mutable
/// cache state and preserves original FontFile2 bytes without transformation.
#[derive(Debug)]
pub(crate) struct CompleteFontPlan {
    pub(crate) postscript_name: String,
    pub(crate) cids: BTreeMap<char, u16>,
    pub(crate) missing_scalars: BTreeSet<char>,
    font_bytes: Vec<u8>,
    kind: FontProgramKind,
    cid_to_gid: Vec<u8>,
    to_unicode: Vec<u8>,
    widths: Vec<(u16, u16)>,
    // FontDescriptor metrics are normalized to 1000ths of this face's em.
    bbox: [i32; 4],
    ascent: i32,
    descent: i32,
    cap_height: i32,
    italic_angle: f32,
    fixed_pitch: bool,
}

/// Validates app-selected packaged provenance, then enters the reusable
/// complete-face encoder. A packaged defect is never downgraded to Base-14.
pub(crate) fn encode_packaged_courier_prime(
    entry: &PdfResolvedFaceBytes,
    visible_scalars: &BTreeSet<char>,
) -> Result<CompleteFontPlan, ExportError> {
    let face = &entry.face;
    let style_index = style_index(face.style);
    if face.source_kind != ResolvedFontSourceKind::Bundled
        || face.family_label != "Courier Prime"
        || face.face_label != courier_style_name(face.style)
        || face.leading_resolver != LeadingResolverKind::Courier
        || entry.face_index != 0
        || entry.bytes.as_ref() != COURIER_PRIME_FACES[style_index]
    {
        return Err(ExportError::RequiredPackagedFontEmbedding);
    }
    let parsed = parse_standalone_face(&entry.bytes, entry.face_index)?;
    let postscript_name = unique_postscript_name(&parsed)?;
    let permissions = parsed
        .permissions()
        .ok_or(ExportError::RequiredPackagedFontEmbedding)?;
    if matches!(permissions, ttf_parser::Permissions::Restricted)
        || !parsed.is_outline_embedding_allowed()
    {
        return Err(ExportError::RequiredPackagedFontEmbedding);
    }
    let tables = parsed.tables();
    if tables.glyf.is_none() || tables.os2.is_none() || tables.post.is_none() {
        return Err(ExportError::RequiredPackagedFontEmbedding);
    }
    encode_complete_face(
        &parsed,
        &postscript_name,
        &face.metrics,
        &entry.bytes,
        FontProgramKind::TrueType,
        visible_scalars,
    )
}

/// Generic seam for WO-004C: eligibility is decided by the caller, while this
/// encoder independently verifies parser/scalar metrics and creates all PDF
/// CID/GID, width, Unicode, normalized descriptor, and complete-program data.
pub(crate) fn encode_complete_face(
    face: &Face<'_>,
    postscript_name: &str,
    metrics: &ResolvedFaceMetrics,
    program_bytes: &[u8],
    kind: FontProgramKind,
    visible_scalars: &BTreeSet<char>,
) -> Result<CompleteFontPlan, ExportError> {
    if !valid_postscript_name(postscript_name)
        || u32::from(face.units_per_em()) != metrics.units_per_em
        || i32::from(face.ascender()) != metrics.ascender
        || i32::from(face.descender()) != metrics.descender
        || i32::from(face.line_gap()) != metrics.line_gap
        || visible_scalars.len() > MAX_PDF_CIDS_PER_FACE
    {
        return Err(ExportError::InvalidPdfFontPayload);
    }
    let underline = face
        .underline_metrics()
        .ok_or(ExportError::InvalidPdfFontPayload)?;
    let underline = parsed_decoration_metrics(underline.position, underline.thickness)?;
    let strikethrough = face
        .strikeout_metrics()
        .ok_or(ExportError::InvalidPdfFontPayload)?;
    let strikethrough = parsed_decoration_metrics(strikethrough.position, strikethrough.thickness)?;
    if underline != metrics.underline || strikethrough != metrics.strikethrough {
        return Err(ExportError::InvalidPdfFontPayload);
    }

    let cff = match kind {
        FontProgramKind::TrueType => None,
        FontProgramKind::Cff => Some(
            face.tables()
                .cff
                .as_ref()
                .ok_or(ExportError::InvalidPdfFontPayload)?,
        ),
    };
    let glyph_zero = face
        .glyph_hor_advance(GlyphId(0))
        .ok_or(ExportError::InvalidPdfFontPayload)?;
    let glyph_zero_width = scale_width(glyph_zero, metrics.units_per_em)?;
    let mut cids = BTreeMap::new();
    let mut missing_scalars = BTreeSet::new();
    let scalar_capacity = visible_scalars
        .len()
        .checked_add(1)
        .ok_or(ExportError::InvalidPdfFontPayload)?;
    let mut glyphs = Vec::with_capacity(scalar_capacity);
    let mut widths = Vec::with_capacity(scalar_capacity);
    let mut cff_widths = BTreeMap::from([(0u16, glyph_zero_width)]);
    glyphs.push(0u16);
    widths.push((0u16, glyph_zero_width));

    for (index, scalar) in visible_scalars.iter().copied().enumerate() {
        let glyph = face.glyph_index(scalar);
        let expected = metrics
            .advance_for(scalar)
            .ok_or(ExportError::InvalidPdfFontPayload)?;
        let is_missing = glyph.map_or(true, |glyph_id| glyph_id.0 == 0);
        if expected.missing_glyph != is_missing {
            return Err(ExportError::InvalidPdfFontPayload);
        }
        let glyph_id = glyph.unwrap_or(GlyphId(0));
        let advance = face
            .glyph_hor_advance(glyph_id)
            .ok_or(ExportError::InvalidPdfFontPayload)?;
        if u32::from(advance) != expected.advance_units {
            return Err(ExportError::InvalidPdfFontPayload);
        }
        if is_missing {
            missing_scalars.insert(scalar);
        }
        let width = scale_width(advance, metrics.units_per_em)?;
        let cid = match cff {
            Some(cff) => {
                let cid = cff.glyph_cid(glyph_id).unwrap_or(glyph_id.0);
                cff_widths.insert(cid, width);
                cid
            }
            None => {
                let cid = u16::try_from(
                    index
                        .checked_add(1)
                        .ok_or(ExportError::InvalidPdfFontPayload)?,
                )
                .map_err(|_| ExportError::InvalidPdfFontPayload)?;
                glyphs.push(glyph_id.0);
                widths.push((cid, width));
                cid
            }
        };
        cids.insert(scalar, cid);
    }

    let (cid_to_gid, to_unicode, widths) = match kind {
        FontProgramKind::TrueType => (
            encode_cid_to_gid(&glyphs)?,
            encode_to_unicode(&cids)?,
            widths,
        ),
        FontProgramKind::Cff => {
            let mut seen = BTreeSet::new();
            let unique = cids
                .iter()
                .filter(|(_, cid)| seen.insert(**cid))
                .map(|(scalar, cid)| (*scalar, *cid))
                .collect::<BTreeMap<_, _>>();
            (
                Vec::new(),
                encode_to_unicode(&unique)?,
                cff_widths.into_iter().collect(),
            )
        }
    };
    let tables = face.tables();
    let head = &tables.head;
    let post = tables
        .post
        .as_ref()
        .ok_or(ExportError::InvalidPdfFontPayload)?;
    let os2 = tables
        .os2
        .as_ref()
        .ok_or(ExportError::InvalidPdfFontPayload)?;
    let cap_height = os2
        .capital_height()
        .map(i32::from)
        .unwrap_or_else(|| i32::from(face.ascender()));
    let units_per_em = metrics.units_per_em;
    let bbox = [
        scale_signed_metric_to_1000(i32::from(head.global_bbox.x_min), units_per_em)?,
        scale_signed_metric_to_1000(i32::from(head.global_bbox.y_min), units_per_em)?,
        scale_signed_metric_to_1000(i32::from(head.global_bbox.x_max), units_per_em)?,
        scale_signed_metric_to_1000(i32::from(head.global_bbox.y_max), units_per_em)?,
    ];
    let ascent = scale_signed_metric_to_1000(i32::from(face.ascender()), units_per_em)?;
    let descent = scale_signed_metric_to_1000(i32::from(face.descender()), units_per_em)?;
    let cap_height = scale_signed_metric_to_1000(cap_height, units_per_em)?;

    Ok(CompleteFontPlan {
        postscript_name: postscript_name.to_owned(),
        cids,
        missing_scalars,
        font_bytes: program_bytes.to_vec(),
        kind,
        cid_to_gid,
        to_unicode,
        widths,
        bbox,
        ascent,
        descent,
        cap_height,
        italic_angle: if post.italic_angle.is_finite() {
            post.italic_angle
        } else {
            return Err(ExportError::InvalidPdfFontPayload);
        },
        fixed_pitch: post.is_monospaced,
    })
}

/// Converts parser decoration fields to the bounded raw representation used
/// by resolved-face metrics, rejecting unusable thickness and subtraction.
fn parsed_decoration_metrics(
    position: i16,
    thickness: i16,
) -> Result<ResolvedDecorationMetrics, ExportError> {
    let position = i32::from(position);
    let thickness = u32::try_from(thickness).map_err(|_| ExportError::InvalidPdfFontPayload)?;
    let thickness_i32 = i32::try_from(thickness).map_err(|_| ExportError::InvalidPdfFontPayload)?;
    if position.unsigned_abs() > MAX_METRIC_UNITS as u32
        || thickness == 0
        || thickness > MAX_METRIC_UNITS as u32
        || position.checked_sub(thickness_i32).is_none()
    {
        return Err(ExportError::InvalidPdfFontPayload);
    }
    Ok(ResolvedDecorationMetrics {
        position,
        thickness,
    })
}

/// Writes the six-object composite-font graph in the caller's stable
/// allocation order and returns its Type0 resource object ID.
pub(crate) fn write_font_objects(
    writer: &mut PdfDocumentWriter,
    plan: &CompleteFontPlan,
) -> Result<PdfObjectId, ExportError> {
    let truetype = plan.kind == FontProgramKind::TrueType;
    let font_file_id = writer.reserve_object()?;
    let descriptor_id = writer.reserve_object()?;
    let cid_map_id = if truetype {
        Some(writer.reserve_object()?)
    } else {
        None
    };
    let descendant_id = writer.reserve_object()?;
    let unicode_id = writer.reserve_object()?;
    let type0_id = writer.reserve_object()?;

    let font_length = u64::try_from(plan.font_bytes.len())
        .map_err(|_| ExportError::OutputResourceLimitExceeded)?;
    let font_file_dict = if truetype {
        format!("/Length1 {font_length}")
    } else {
        "/Subtype /CIDFontType0C".to_owned()
    }
    .into_bytes();
    writer.write_stream(
        font_file_id,
        font_file_dict,
        plan.font_bytes.clone(),
        Vec::new(),
    )?;

    let mut flags = 32i32; // Nonsymbolic; the CMap maps Unicode explicitly.
    if plan.fixed_pitch {
        flags |= 1;
    }
    if plan.italic_angle != 0.0 {
        flags |= 64;
    }
    let descriptor = format!(
        "<< /Type /FontDescriptor /FontName /{} /Flags {} /FontBBox [{} {} {} {}] /ItalicAngle {:.3} /Ascent {} /Descent {} /CapHeight {} /StemV 80 /{} {} 0 R >>",
        plan.postscript_name,
        flags,
        plan.bbox[0],
        plan.bbox[1],
        plan.bbox[2],
        plan.bbox[3],
        plan.italic_angle,
        plan.ascent,
        plan.descent,
        plan.cap_height,
        if truetype { "FontFile2" } else { "FontFile3" },
        font_file_id.0,
    )
    .into_bytes();
    writer.write_object(descriptor_id, descriptor, vec![font_file_id])?;

    let widths = serialize_widths(&plan.widths)?;
    let (subtype, cid_map_entry, descendant_refs) = match cid_map_id {
        Some(cid_map_id) => {
            writer.write_stream(cid_map_id, Vec::new(), plan.cid_to_gid.clone(), Vec::new())?;
            (
                "CIDFontType2",
                format!(" /CIDToGIDMap {} 0 R", cid_map_id.0),
                vec![descriptor_id, cid_map_id],
            )
        }
        None => ("CIDFontType0", String::new(), vec![descriptor_id]),
    };
    let descendant = format!(
        "<< /Type /Font /Subtype /{} /BaseFont /{} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {} 0 R /DW 1000 /W {}{} >>",
        subtype,
        plan.postscript_name,
        descriptor_id.0,
        widths,
        cid_map_entry,
    )
    .into_bytes();
    writer.write_object(descendant_id, descendant, descendant_refs)?;

    writer.write_stream(unicode_id, Vec::new(), plan.to_unicode.clone(), Vec::new())?;
    let type0 = format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /{} /Encoding /Identity-H /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>",
        plan.postscript_name,
        descendant_id.0,
        unicode_id.0,
    )
    .into_bytes();
    writer.write_object(type0_id, type0, vec![descendant_id, unicode_id])?;
    Ok(type0_id)
}

fn parse_standalone_face(bytes: &[u8], face_index: u32) -> Result<Face<'_>, ExportError> {
    if face_index != 0 || bytes.get(..4) != Some(&[0, 1, 0, 0]) || bytes.starts_with(b"ttcf") {
        return Err(ExportError::RequiredPackagedFontEmbedding);
    }
    let face =
        Face::parse(bytes, face_index).map_err(|_| ExportError::RequiredPackagedFontEmbedding)?;
    if face.is_variable() {
        return Err(ExportError::RequiredPackagedFontEmbedding);
    }
    Ok(face)
}

pub(crate) fn sfnt_version(bytes: &[u8], face_index: u32) -> Option<[u8; 4]> {
    let offset = if bytes.starts_with(b"ttcf") {
        let count = u32::from_be_bytes(bytes.get(8..12)?.try_into().ok()?);
        if face_index >= count {
            return None;
        }
        let entry = usize::try_from(face_index)
            .ok()?
            .checked_mul(4)?
            .checked_add(12)?;
        let end = entry.checked_add(4)?;
        usize::try_from(u32::from_be_bytes(bytes.get(entry..end)?.try_into().ok()?)).ok()?
    } else if face_index == 0 {
        0
    } else {
        return None;
    };
    bytes.get(offset..offset.checked_add(4)?)?.try_into().ok()
}

pub(crate) fn extract_collection_face(bytes: &[u8], face_index: u32) -> Option<Vec<u8>> {
    let version = sfnt_version(bytes, face_index)?;
    let raw = RawFace::parse(bytes, face_index).ok()?;
    let mut tables = Vec::new();
    for record in raw.table_records {
        let tag = record.tag.to_bytes();
        if &tag == b"DSIG" {
            continue;
        }
        let start = usize::try_from(record.offset).ok()?;
        let end = start.checked_add(usize::try_from(record.length).ok()?)?;
        tables.push((tag, bytes.get(start..end)?));
    }
    tables.sort_by_key(|(tag, _)| *tag);
    if !tables.iter().any(|(tag, _)| tag == b"head") {
        return None;
    }
    let count = u16::try_from(tables.len()).ok()?;
    let entry_selector = count.checked_ilog2()?;
    let search_range = u16::try_from(16u32.checked_shl(entry_selector)?).ok()?;
    let range_shift = u16::try_from(16 * u32::from(count) - u32::from(search_range)).ok()?;
    let header_len = 12usize.checked_add(usize::from(count).checked_mul(16)?)?;

    let mut buffer = Vec::with_capacity(header_len);
    buffer.extend_from_slice(&version);
    buffer.extend_from_slice(&count.to_be_bytes());
    buffer.extend_from_slice(&search_range.to_be_bytes());
    buffer.extend_from_slice(&u16::try_from(entry_selector).ok()?.to_be_bytes());
    buffer.extend_from_slice(&range_shift.to_be_bytes());
    let mut data = Vec::new();
    let mut head_offset = None;
    for (tag, table) in &tables {
        let offset = u32::try_from(header_len.checked_add(data.len())?).ok()?;
        let length = u32::try_from(table.len()).ok()?;
        let checksum = if tag == b"head" {
            let mut copy = table.to_vec();
            copy.get_mut(8..12)?.fill(0);
            head_offset = Some(usize::try_from(offset).ok()?);
            data.extend_from_slice(&copy);
            word_checksum(&copy)
        } else {
            data.extend_from_slice(table);
            word_checksum(table)
        };
        data.resize(data.len().next_multiple_of(4), 0);
        buffer.extend_from_slice(tag);
        buffer.extend_from_slice(&checksum.to_be_bytes());
        buffer.extend_from_slice(&offset.to_be_bytes());
        buffer.extend_from_slice(&length.to_be_bytes());
    }
    buffer.extend_from_slice(&data);
    let adjustment = 0xB1B0_AFBAu32.wrapping_sub(word_checksum(&buffer));
    let start = head_offset?.checked_add(8)?;
    buffer
        .get_mut(start..start.checked_add(4)?)?
        .copy_from_slice(&adjustment.to_be_bytes());
    Some(buffer)
}

fn word_checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, chunk| {
        let mut word = [0u8; 4];
        if let Some(slot) = word.get_mut(..chunk.len()) {
            slot.copy_from_slice(chunk);
        }
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

fn unique_postscript_name(face: &Face<'_>) -> Result<String, ExportError> {
    let names = face
        .names()
        .into_iter()
        .filter(|name| name.name_id == 6)
        .filter_map(|name| name.to_string())
        .collect::<BTreeSet<_>>();
    if names.len() != 1 {
        return Err(ExportError::RequiredPackagedFontEmbedding);
    }
    let name = names
        .into_iter()
        .next()
        .ok_or(ExportError::RequiredPackagedFontEmbedding)?;
    if !valid_postscript_name(&name) {
        return Err(ExportError::RequiredPackagedFontEmbedding);
    }
    Ok(name.to_owned())
}

fn style_index(style: FaceStyle) -> usize {
    match style {
        FaceStyle::Regular => 0,
        FaceStyle::Bold => 1,
        FaceStyle::Italic => 2,
        FaceStyle::BoldItalic => 3,
    }
}

fn courier_style_name(style: FaceStyle) -> &'static str {
    match style {
        FaceStyle::Regular => "Courier Prime Regular",
        FaceStyle::Bold => "Courier Prime Bold",
        FaceStyle::Italic => "Courier Prime Italic",
        FaceStyle::BoldItalic => "Courier Prime Bold Italic",
    }
}

fn scale_width(advance: u16, units_per_em: u32) -> Result<u16, ExportError> {
    if units_per_em == 0 {
        return Err(ExportError::InvalidPdfFontPayload);
    }
    let numerator = u64::from(advance)
        .checked_mul(1000)
        .and_then(|value| value.checked_add(u64::from(units_per_em) / 2))
        .ok_or(ExportError::InvalidPdfFontPayload)?;
    let width = numerator / u64::from(units_per_em);
    u16::try_from(width).map_err(|_| ExportError::InvalidPdfFontPayload)
}

/// Converts a signed font-space metric to PDF's 1000ths-of-an-em descriptor
/// space, rounding exact halves away from zero.
fn scale_signed_metric_to_1000(metric: i32, units_per_em: u32) -> Result<i32, ExportError> {
    if units_per_em == 0 {
        return Err(ExportError::InvalidPdfFontPayload);
    }
    let denominator = i64::from(units_per_em);
    let numerator = i64::from(metric)
        .checked_mul(1000)
        .ok_or(ExportError::InvalidPdfFontPayload)?;
    let quotient = numerator / denominator;
    let remainder = numerator % denominator;
    let twice_remainder = remainder
        .checked_abs()
        .and_then(|value| value.checked_mul(2))
        .ok_or(ExportError::InvalidPdfFontPayload)?;
    let rounded = if twice_remainder >= denominator {
        quotient
            .checked_add(if numerator < 0 { -1 } else { 1 })
            .ok_or(ExportError::InvalidPdfFontPayload)?
    } else {
        quotient
    };
    i32::try_from(rounded).map_err(|_| ExportError::InvalidPdfFontPayload)
}

fn encode_cid_to_gid(glyphs: &[u16]) -> Result<Vec<u8>, ExportError> {
    let capacity = glyphs
        .len()
        .checked_mul(2)
        .ok_or(ExportError::InvalidPdfFontPayload)?;
    let mut bytes = Vec::with_capacity(capacity);
    for glyph in glyphs {
        bytes.extend_from_slice(&glyph.to_be_bytes());
    }
    Ok(bytes)
}

fn encode_to_unicode(cids: &BTreeMap<char, u16>) -> Result<Vec<u8>, ExportError> {
    let mut output = b"/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /ScriptCraft-ToUnicode def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n".to_vec();
    for block in cids.iter().collect::<Vec<_>>().chunks(100) {
        output.extend_from_slice(format!("{} beginbfchar\n", block.len()).as_bytes());
        for (scalar, cid) in block {
            let mut utf16 = [0u16; 2];
            let encoded = scalar.encode_utf16(&mut utf16);
            output.extend_from_slice(format!("<{cid:04X}> <").as_bytes());
            for unit in encoded {
                output.extend_from_slice(format!("{unit:04X}").as_bytes());
            }
            output.extend_from_slice(b">\n");
        }
        output.extend_from_slice(b"endbfchar\n");
    }
    output.extend_from_slice(b"endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    Ok(output)
}

fn serialize_widths(widths: &[(u16, u16)]) -> Result<String, ExportError> {
    if widths.is_empty() {
        return Ok("[]".to_owned());
    }
    let mut serialized = String::from("[");
    let mut previous: Option<u16> = None;
    for &(cid, width) in widths {
        if previous.and_then(|p| p.checked_add(1)) == Some(cid) {
            serialized.push(' ');
        } else {
            if previous.is_some() {
                serialized.push_str("] ");
            }
            serialized.push_str(&format!("{cid} ["));
        }
        serialized.push_str(&width.to_string());
        previous = Some(cid);
    }
    serialized.push_str("]] ");
    Ok(serialized)
}
