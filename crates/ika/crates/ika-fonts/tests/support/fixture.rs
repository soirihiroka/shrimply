//! Synthetic TrueType font for offline tests of explicit font assets.
const FAMILY: &str = "Shrimply Test";
const UNITS_PER_EM: u16 = 1000;
const ADVANCE: u16 = 600;
const ASCENT: u16 = 800;
const DESCENT: i16 = -200;
const LEFT: u16 = 60;
const RIGHT: u16 = 540;
const TOP: u16 = 700;

fn words(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|word| word.to_be_bytes()).collect()
}

fn checksum(table: &[u8]) -> u32 {
    table.chunks(4).fold(0u32, |sum, chunk| {
        let mut word = [0; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

pub(crate) fn bytes() -> Vec<u8> {
    // A single outlined glyph, a blank space, and .notdef. Deliberately omit
    // Ω and CJK so tests can distinguish explicit assets from ambient fallbacks.
    let coverage = (' '..='~').chain("السلم".chars());
    let mut characters: Vec<_> = coverage.map(u32::from).collect();
    characters.sort_unstable();
    characters.dedup();
    let count = characters.len() as u32;
    let mut cmap = words(&[0, 1, 3, 10, 0, 12, 12, 0]); // Windows Unicode UCS-4, format 12.
    for value in [16 + 12 * count, 0, count] {
        cmap.extend(value.to_be_bytes());
    }
    for character in characters {
        let glyph = if character == u32::from(' ') {
            1_u32
        } else {
            2
        };
        for value in [character, character, glyph] {
            cmap.extend(value.to_be_bytes());
        }
    }

    let names = [
        (1, FAMILY),
        (2, "Regular"),
        (4, FAMILY),
        (6, "ShrimplyTest"),
    ];
    let mut name = words(&[0, names.len() as u16, 6 + 12 * names.len() as u16]);
    let mut strings = Vec::new();
    for (id, text) in names {
        let units: Vec<_> = text.encode_utf16().collect();
        name.extend(words(&[
            3,
            1,
            0x0409,
            id,
            2 * units.len() as u16,
            strings.len() as u16,
        ]));
        strings.extend(words(&units));
    }
    name.extend(strings);

    // One on-curve rectangle. The glyph stores signed deltas from the preceding point.
    let mut glyf = words(&[1, LEFT, 0, RIGHT, TOP, 3, 0]);
    glyf.extend([1, 1, 1, 1]);
    glyf.extend(words(&[
        LEFT,
        0,
        RIGHT - LEFT,
        0,
        0,
        TOP,
        0,
        -(TOP as i16) as u16,
    ]));
    let loca = words(&[0, 0, 0, (glyf.len() / 2) as u16]);

    let head = words(&[
        1,
        0,
        1,
        0,
        0,
        0,
        0x5f0f,
        0x3cf5,
        0,
        UNITS_PER_EM,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0, // Creation and modification timestamps.
        LEFT,
        0,
        RIGHT,
        TOP,
        0,
        8,
        2,
        0,
        0,
    ]);
    let hhea = words(&[
        1,
        0,
        ASCENT,
        DESCENT as u16,
        0,
        ADVANCE,
        0,
        ADVANCE - RIGHT,
        RIGHT,
        1,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        3,
    ]);
    let hmtx = words(&[ADVANCE, 0, ADVANCE, 0, ADVANCE, LEFT]);
    let maxp = words(&[1, 0, 3, 4, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]);
    let mut os2 = words(&[
        0, ADVANCE, 400, 5, 0, 650, 600, 0, 75, 650, 600, 0, 350, 50, 300, 0, 0, 0, 0, 0,
        0, // PANOSE.
        0, 0x2001, 0, 0, 0, 0, 0, 0, // Basic Latin and Arabic.
    ]);
    os2.extend(b"SHRP");
    os2.extend(words(&[
        0x40,
        32,
        0x0645,
        ASCENT,
        DESCENT as u16,
        0,
        ASCENT,
        (-DESCENT) as u16,
    ]));
    let post = words(&[
        3,
        0,
        0,
        0,
        (-100_i16) as u16,
        50,
        0,
        1,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
    ]);

    let tables = [
        (*b"OS/2", os2),
        (*b"cmap", cmap),
        (*b"glyf", glyf),
        (*b"head", head),
        (*b"hhea", hhea),
        (*b"hmtx", hmtx),
        (*b"loca", loca),
        (*b"maxp", maxp),
        (*b"name", name),
        (*b"post", post),
    ];
    let count = tables.len() as u16;
    let directory = 16 * count;
    let selector = count.ilog2() as u16;
    let search_range = 16 << selector;
    let mut font = words(&[
        1,
        0,
        count,
        search_range,
        selector,
        directory - search_range,
    ]);
    let mut body = Vec::new();
    let mut head_adjustment = 0;
    for (tag, table) in tables {
        let offset = usize::from(12 + directory) + body.len();
        if &tag == b"head" {
            head_adjustment = offset + 8;
        }
        font.extend(tag);
        for value in [checksum(&table), offset as u32, table.len() as u32] {
            font.extend(value.to_be_bytes());
        }
        body.extend(table);
        body.resize(body.len().next_multiple_of(4), 0);
    }
    font.extend(body);
    let adjustment = 0xb1b0_afba_u32.wrapping_sub(checksum(&font));
    font[head_adjustment..head_adjustment + 4].copy_from_slice(&adjustment.to_be_bytes());
    font
}
