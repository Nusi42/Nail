//! A tiny TrueType font built in code, for tests of web fonts in mail
//! (ADR 0276): one glyph (a triangle) for `A`, nothing else. It is made
//! here, byte by byte, so it carries no third-party licence, and it is
//! complete enough for browsers' font sanitizers to load it.

/// The family name the font declares.
pub const TINY_FONT_FAMILY: &str = "Nail Test";

/// Units per em of the font.
const UNITS_PER_EM: u16 = 1000;
/// Advance width of both glyphs.
const ADVANCE: u16 = 500;
/// The triangle of `A`: its points.
const POINTS: [(i16, i16); 3] = [(0, 0), (400, 0), (200, 700)];
/// The bounding box of `A`: `x_max`, `y_max`.
const BOX: (i16, i16) = (400, 700);
/// What `head.checkSumAdjustment` makes the font's checksum.
const CHECKSUM_MAGIC: u32 = 0xB1B0_AFBA;

/// Big-endian writer of table data.
#[derive(Default)]
struct Out(Vec<u8>);

impl Out {
    fn u16(&mut self, value: u16) -> &mut Self {
        self.0.extend_from_slice(&value.to_be_bytes());
        self
    }
    fn i16(&mut self, value: i16) -> &mut Self {
        self.0.extend_from_slice(&value.to_be_bytes());
        self
    }
    fn u32(&mut self, value: u32) -> &mut Self {
        self.0.extend_from_slice(&value.to_be_bytes());
        self
    }
    fn bytes(&mut self, value: &[u8]) -> &mut Self {
        self.0.extend_from_slice(value);
        self
    }
    fn zeros(&mut self, count: usize) -> &mut Self {
        self.0.resize(self.0.len() + count, 0);
        self
    }
    fn done(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.0)
    }
}

/// The OpenType checksum of `data` (big-endian words, zero padded).
pub fn table_checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, chunk| {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

/// The font file (`font/ttf`).
#[must_use]
pub fn tiny_ttf() -> Vec<u8> {
    let tables: [(&[u8; 4], Vec<u8>); 10] = [
        (b"OS/2", os2()),
        (b"cmap", cmap()),
        (b"glyf", glyf()),
        (b"head", head()),
        (b"hhea", hhea()),
        (b"hmtx", hmtx()),
        (b"loca", loca()),
        (b"maxp", maxp()),
        (b"name", name()),
        (b"post", post()),
    ];
    let count = u16::try_from(tables.len()).unwrap_or(u16::MAX);
    // 10 tables: the largest power of two not above it is 8 = 2^3.
    let (search_range, entry_selector) = (8 * 16, 3);
    let mut out = Out::default();
    out.u32(0x0001_0000)
        .u16(count)
        .u16(search_range)
        .u16(entry_selector)
        .u16(count * 16 - search_range);
    let mut offset = 12 + 16 * tables.len();
    let mut head_at = 0;
    for (tag, data) in &tables {
        if *tag == b"head" {
            head_at = offset;
        }
        out.bytes(*tag)
            .u32(table_checksum(data))
            .u32(u32::try_from(offset).unwrap_or(u32::MAX))
            .u32(u32::try_from(data.len()).unwrap_or(u32::MAX));
        offset += data.len().next_multiple_of(4);
    }
    for (_, data) in &tables {
        out.bytes(data)
            .zeros(data.len().next_multiple_of(4) - data.len());
    }
    let mut font = out.done();
    let adjustment = CHECKSUM_MAGIC.wrapping_sub(table_checksum(&font));
    font[head_at + 8..head_at + 12].copy_from_slice(&adjustment.to_be_bytes());
    font
}

fn head() -> Vec<u8> {
    Out::default()
        .u32(0x0001_0000) // version
        .u32(0x0001_0000) // fontRevision
        .u32(0) // checkSumAdjustment, set by `tiny_ttf`
        .u32(0x5F0F_3CF5) // magicNumber
        .u16(0x000B) // flags
        .u16(UNITS_PER_EM)
        .zeros(16) // created, modified
        .i16(0)
        .i16(0)
        .i16(BOX.0)
        .i16(BOX.1)
        .u16(0) // macStyle
        .u16(8) // lowestRecPPEM
        .i16(2) // fontDirectionHint
        .i16(0) // indexToLocFormat: short
        .i16(0) // glyphDataFormat
        .done()
}

fn hhea() -> Vec<u8> {
    Out::default()
        .u32(0x0001_0000)
        .i16(800) // ascender
        .i16(-200) // descender
        .i16(0) // lineGap
        .u16(ADVANCE) // advanceWidthMax
        .i16(0) // minLeftSideBearing
        .i16(0) // minRightSideBearing
        .i16(BOX.0) // xMaxExtent
        .i16(1) // caretSlopeRise
        .i16(0) // caretSlopeRun
        .i16(0) // caretOffset
        .zeros(8) // reserved
        .i16(0) // metricDataFormat
        .u16(2) // numberOfHMetrics
        .done()
}

fn maxp() -> Vec<u8> {
    let mut out = Out::default();
    out.u32(0x0001_0000)
        .u16(2) // numGlyphs
        .u16(3) // maxPoints
        .u16(1) // maxContours
        .u16(0) // maxCompositePoints
        .u16(0) // maxCompositeContours
        .u16(2); // maxZones
    out.zeros(2 * 8).done()
}

fn hmtx() -> Vec<u8> {
    Out::default()
        .u16(ADVANCE)
        .i16(0)
        .u16(ADVANCE)
        .i16(0)
        .done()
}

/// Glyph 0 (`.notdef`) is empty; glyph 1 is the triangle.
fn glyf() -> Vec<u8> {
    let mut out = Out::default();
    out.i16(1) // numberOfContours
        .i16(0)
        .i16(0)
        .i16(BOX.0)
        .i16(BOX.1)
        .u16(2) // endPtsOfContours
        .u16(0); // instructionLength
    // On-curve points with 16-bit coordinate deltas.
    out.bytes(&[0x01; POINTS.len()]);
    let mut previous = (0i16, 0i16);
    let deltas: Vec<(i16, i16)> = POINTS
        .iter()
        .map(|&(x, y)| {
            let delta = (x - previous.0, y - previous.1);
            previous = (x, y);
            delta
        })
        .collect();
    for (dx, _) in &deltas {
        out.i16(*dx);
    }
    for (_, dy) in &deltas {
        out.i16(*dy);
    }
    let mut glyph = out.done();
    // Short `loca` offsets count words.
    glyph.resize(glyph.len().next_multiple_of(2), 0);
    glyph
}

fn loca() -> Vec<u8> {
    let half = u16::try_from(glyf().len() / 2).unwrap_or(u16::MAX);
    Out::default().u16(0).u16(0).u16(half).done()
}

/// Maps `A` to glyph 1 (format 4).
fn cmap() -> Vec<u8> {
    let a = u16::from(b'A');
    let mut subtable = Out::default();
    subtable
        .u16(4) // format
        .u16(32) // length
        .u16(0) // language
        .u16(4) // segCountX2
        .u16(4) // searchRange
        .u16(1) // entrySelector
        .u16(0) // rangeShift
        .u16(a)
        .u16(0xFFFF) // endCode
        .u16(0) // reservedPad
        .u16(a)
        .u16(0xFFFF) // startCode
        .u16(1u16.wrapping_sub(a))
        .u16(1) // idDelta
        .u16(0)
        .u16(0); // idRangeOffset
    let subtable = subtable.done();
    Out::default()
        .u16(0) // version
        .u16(1) // numTables
        .u16(3) // Windows
        .u16(1) // Unicode BMP
        .u32(12)
        .bytes(&subtable)
        .done()
}

fn os2() -> Vec<u8> {
    let mut out = Out::default();
    out.u16(4) // version
        .i16(500) // xAvgCharWidth
        .u16(400) // usWeightClass
        .u16(5) // usWidthClass
        .u16(0); // fsType: installable
    for value in [650, 600, 0, 75, 650, 600, 0, 350, 50, 300] {
        out.i16(value); // sub- and superscript, strikeout
    }
    out.i16(0) // sFamilyClass
        .zeros(10) // panose
        .u32(1) // ulUnicodeRange1: Basic Latin
        .zeros(12)
        .bytes(b"NONE") // achVendID
        .u16(0x0040) // fsSelection: regular
        .u16(u16::from(b'A'))
        .u16(u16::from(b'A'))
        .i16(800) // sTypoAscender
        .i16(-200) // sTypoDescender
        .i16(0) // sTypoLineGap
        .u16(800) // usWinAscent
        .u16(200) // usWinDescent
        .u32(1) // ulCodePageRange1: Latin 1
        .u32(0)
        .i16(500) // sxHeight
        .i16(700) // sCapHeight
        .u16(0) // usDefaultChar
        .u16(0x20) // usBreakChar
        .u16(0) // usMaxContext
        .done()
}

/// Family, subfamily, full and PostScript names (Windows, UTF-16BE).
fn name() -> Vec<u8> {
    let postscript = TINY_FONT_FAMILY.replace(' ', "");
    let names: [(u16, &str); 4] = [
        (1, TINY_FONT_FAMILY),
        (2, "Regular"),
        (4, TINY_FONT_FAMILY),
        (6, &postscript),
    ];
    let encoded: Vec<Vec<u8>> = names
        .iter()
        .map(|(_, text)| text.encode_utf16().flat_map(u16::to_be_bytes).collect())
        .collect();
    let count = u16::try_from(names.len()).unwrap_or(u16::MAX);
    let mut out = Out::default();
    out.u16(0).u16(count).u16(6 + 12 * count);
    let mut offset = 0u16;
    for ((id, _), text) in names.iter().zip(&encoded) {
        let length = u16::try_from(text.len()).unwrap_or(u16::MAX);
        out.u16(3)
            .u16(1)
            .u16(0x0409)
            .u16(*id)
            .u16(length)
            .u16(offset);
        offset += length;
    }
    for text in &encoded {
        out.bytes(text);
    }
    out.done()
}

fn post() -> Vec<u8> {
    Out::default()
        .u32(0x0003_0000) // version 3: no glyph names
        .u32(0) // italicAngle
        .i16(-100) // underlinePosition
        .i16(50) // underlineThickness
        .u32(0) // isFixedPitch
        .zeros(16)
        .done()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u16_at(font: &[u8], at: usize) -> u16 {
        u16::from_be_bytes([font[at], font[at + 1]])
    }

    fn u32_at(font: &[u8], at: usize) -> u32 {
        u32::from_be_bytes([font[at], font[at + 1], font[at + 2], font[at + 3]])
    }

    #[test]
    fn the_font_is_a_well_formed_sfnt() {
        let font = tiny_ttf();
        assert_eq!(u32_at(&font, 0), 0x0001_0000);
        let count = usize::from(u16_at(&font, 4));
        assert_eq!(count, 10);
        let mut tags = Vec::new();
        for i in 0..count {
            let record = 12 + 16 * i;
            let tag = font[record..record + 4].to_vec();
            let offset = usize::try_from(u32_at(&font, record + 8)).unwrap();
            let length = usize::try_from(u32_at(&font, record + 12)).unwrap();
            assert_eq!(offset % 4, 0, "tables are aligned");
            assert!(offset + length <= font.len());
            let data = &font[offset..offset + length];
            if tag != b"head" {
                assert_eq!(table_checksum(data), u32_at(&font, record + 4));
            }
            tags.push(tag);
        }
        let mut sorted = tags.clone();
        sorted.sort();
        assert_eq!(tags, sorted, "the directory is sorted by tag");
        assert_eq!(table_checksum(&font), CHECKSUM_MAGIC);
    }

    #[test]
    fn tables_have_their_fixed_sizes() {
        assert_eq!(head().len(), 54);
        assert_eq!(hhea().len(), 36);
        assert_eq!(maxp().len(), 32);
        assert_eq!(os2().len(), 96);
        assert_eq!(post().len(), 32);
        assert_eq!(cmap().len(), 12 + 32);
        assert_eq!(glyf().len() % 2, 0);
        assert_eq!(usize::from(u16_at(&loca(), 4)) * 2, glyf().len());
    }
}
