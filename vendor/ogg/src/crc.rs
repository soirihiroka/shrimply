const POLY: u32 = 0x04c1_1db7;

const fn build_crc_table() -> [[u32; 256]; 8] {
    let mut table = [[0u32; 256]; 8];
    let mut i = 0;
    while i < 256 {
        let mut crc = (i as u32) << 24;
        let mut bit = 0;
        while bit < 8 {
            crc = if (crc & 0x8000_0000) != 0 {
                (crc << 1) ^ POLY
            } else {
                crc << 1
            };
            bit += 1;
        }
        table[0][i] = crc;
        i += 1;
    }
    let mut i = 0;
    while i < 256 {
        let mut j = 1;
        while j < 8 {
            let prev = table[j - 1][i];
            table[j][i] = table[0][(prev >> 24) as usize] ^ (prev << 8);
            j += 1;
        }
        i += 1;
    }
    table
}

const CRC_LOOKUP: [[u32; 256]; 8] = build_crc_table();

pub unsafe fn update(mut crc: u32, mut ptr: *const u8, mut len: usize) -> u32 {
    while len >= 8 {
        let b0 = unsafe { *ptr };
        let b1 = unsafe { *ptr.add(1) };
        let b2 = unsafe { *ptr.add(2) };
        let b3 = unsafe { *ptr.add(3) };
        let b4 = unsafe { *ptr.add(4) };
        let b5 = unsafe { *ptr.add(5) };
        let b6 = unsafe { *ptr.add(6) };
        let b7 = unsafe { *ptr.add(7) };
        crc ^= u32::from_be_bytes([b0, b1, b2, b3]);
        crc = CRC_LOOKUP[7][(crc >> 24) as usize]
            ^ CRC_LOOKUP[6][((crc >> 16) & 0xff) as usize]
            ^ CRC_LOOKUP[5][((crc >> 8) & 0xff) as usize]
            ^ CRC_LOOKUP[4][(crc & 0xff) as usize]
            ^ CRC_LOOKUP[3][b4 as usize]
            ^ CRC_LOOKUP[2][b5 as usize]
            ^ CRC_LOOKUP[1][b6 as usize]
            ^ CRC_LOOKUP[0][b7 as usize];
        ptr = unsafe { ptr.add(8) };
        len -= 8;
    }
    while len > 0 {
        let byte = unsafe { *ptr };
        crc = (crc << 8) ^ CRC_LOOKUP[0][(((crc >> 24) as u8) ^ byte) as usize];
        ptr = unsafe { ptr.add(1) };
        len -= 1;
    }
    crc
}
