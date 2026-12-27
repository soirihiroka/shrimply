/// Safe, bounds-checked LZO1X block decompressor for legacy Procreate `.chunk` tiles.
pub fn decompress(src: &[u8], max_len: usize) -> Result<Vec<u8>, String> {
    if src.is_empty() {
        return Err("empty LZO1X stream".into());
    }
    let mut out = Vec::new();
    out.try_reserve(max_len).map_err(|e| e.to_string())?;

    let mut ip = 0usize;

    let next_byte = |ip: &mut usize| -> Result<usize, String> {
        let b = *src.get(*ip).ok_or("truncated LZO1X stream")?;
        *ip += 1;
        Ok(usize::from(b))
    };

    let read_ext_len = |ip: &mut usize, base: usize| -> Result<usize, String> {
        let mut len = base;
        loop {
            let b = next_byte(ip)?;
            if b == 0 {
                len = len.checked_add(255).ok_or("LZO1X length overflow")?;
            } else {
                return len
                    .checked_add(b)
                    .ok_or_else(|| "LZO1X length overflow".into());
            }
        }
    };

    let copy_literals = |ip: &mut usize, out: &mut Vec<u8>, count: usize| -> Result<(), String> {
        let end = ip.checked_add(count).ok_or("LZO1X literal overflow")?;
        if end > src.len() {
            return Err("truncated LZO1X literal run".into());
        }
        if out.len().checked_add(count).is_none_or(|n| n > max_len) {
            return Err("LZO1X output exceeds expected tile size".into());
        }
        out.extend_from_slice(&src[*ip..end]);
        *ip = end;
        Ok(())
    };

    let copy_match = |out: &mut Vec<u8>, dist: usize, count: usize| -> Result<(), String> {
        if dist == 0 || dist > out.len() {
            return Err("invalid LZO1X match distance".into());
        }
        if out.len().checked_add(count).is_none_or(|n| n > max_len) {
            return Err("LZO1X output exceeds expected tile size".into());
        }
        let start = out.len() - dist;
        for i in 0..count {
            let byte = out[start + i];
            out.push(byte);
        }
        Ok(())
    };

    enum State {
        Main,
        FirstLiteralRun,
        Match(usize),
        MatchDone(usize),
    }

    let mut state = if src[0] > 17 {
        let t = usize::from(src[0]) - 17;
        ip = 1;
        copy_literals(&mut ip, &mut out, t)?;
        if t < 4 {
            let next_t = next_byte(&mut ip)?;
            State::Match(next_t)
        } else {
            State::FirstLiteralRun
        }
    } else {
        State::Main
    };

    loop {
        state = match state {
            State::Main => {
                let mut t = next_byte(&mut ip)?;
                if t >= 16 {
                    State::Match(t)
                } else {
                    if t == 0 {
                        t = read_ext_len(&mut ip, 15)?;
                    }
                    copy_literals(&mut ip, &mut out, t + 3)?;
                    State::FirstLiteralRun
                }
            }
            State::FirstLiteralRun => {
                let t = next_byte(&mut ip)?;
                if t >= 16 {
                    State::Match(t)
                } else {
                    let b = next_byte(&mut ip)?;
                    let dist = 1 + 0x0800 + (t >> 2) + (b << 2);
                    copy_match(&mut out, dist, 3)?;
                    State::MatchDone(t & 3)
                }
            }
            State::Match(mut t) => {
                if t >= 64 {
                    let b = next_byte(&mut ip)?;
                    let dist = 1 + ((t >> 2) & 7) + (b << 3);
                    copy_match(&mut out, dist, (t >> 5) + 1)?;
                    State::MatchDone(t & 3)
                } else if t >= 32 {
                    t &= 31;
                    if t == 0 {
                        t = read_ext_len(&mut ip, 31)?;
                    }
                    let b0 = next_byte(&mut ip)?;
                    let b1 = next_byte(&mut ip)?;
                    let dist = 1 + (b0 >> 2) + (b1 << 6);
                    copy_match(&mut out, dist, t + 2)?;
                    State::MatchDone(b0 & 3)
                } else if t >= 16 {
                    let mut dist = (t & 8) << 11;
                    t &= 7;
                    if t == 0 {
                        t = read_ext_len(&mut ip, 7)?;
                    }
                    let b0 = next_byte(&mut ip)?;
                    let b1 = next_byte(&mut ip)?;
                    dist += (b0 >> 2) + (b1 << 6);
                    if dist == 0 {
                        if t != 1 {
                            return Err("invalid LZO1X EOF marker".into());
                        }
                        return Ok(out);
                    }
                    dist += 0x4000;
                    copy_match(&mut out, dist, t + 2)?;
                    State::MatchDone(b0 & 3)
                } else {
                    let b = next_byte(&mut ip)?;
                    let dist = 1 + (t >> 2) + (b << 2);
                    copy_match(&mut out, dist, 2)?;
                    State::MatchDone(t & 3)
                }
            }
            State::MatchDone(trailing) => {
                if trailing == 0 {
                    State::Main
                } else {
                    copy_literals(&mut ip, &mut out, trailing)?;
                    let next_t = next_byte(&mut ip)?;
                    State::Match(next_t)
                }
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::decompress;

    #[test]
    fn empty_eof_and_invalid_eof() {
        assert_eq!(
            decompress(&[0x11, 0x00, 0x00], 64).unwrap(),
            Vec::<u8>::new()
        );
        // t = 18 -> initial literal run of 1 byte, then truncated
        assert!(decompress(&[0x12, 0x00, 0x00], 64).is_err());
        // M4 with dist == 0 but t != 1 (0x12 after literal run of 4 bytes -> t & 7 == 2 != 1)
        let bad_eof = [17 + 4, 1, 2, 3, 4, 0x12, 0x00, 0x00];
        assert!(decompress(&bad_eof, 64).is_err());
    }

    #[test]
    fn initial_literals_m2_and_m1_matches() {
        // Initial literal run of 3 bytes (< 4 -> goes straight to Match):
        // src[0] = 17 + 3 = 20, literals = [10, 20, 30]
        // M2 match: t >= 64; copy 3 bytes at dist 3 with 1 trailing literal:
        //   (t >> 5) + 1 = 3 -> t >> 5 = 2 (0x40)
        //   dist = 1 + ((t >> 2) & 7) + (b << 3) = 3 -> ((t >> 2) & 7) = 2 (0x08), b = 0
        //   trailing = 1 (0x01) -> t = 0x49, b = 0x00
        //   trailing literal = [40]
        // Next goes to Match(next_t): M1 match (t < 16), copy 2 bytes at dist 2, trailing 0:
        //   dist = 1 + (t >> 2) + (b << 2) = 2 -> (t >> 2) = 1 (0x04), b = 0, trailing = 0 -> t = 0x04, b = 0x00
        // EOF: [0x11, 0x00, 0x00]
        let stream = [
            20, 10, 20, 30, // lit [10, 20, 30]
            0x49, 0x00, 40, // M2: copy 3 from dist 3 -> [10, 20, 30], then lit [40]
            0x04, 0x00, // M1: copy 2 from dist 2 -> [30, 40]
            0x11, 0x00, 0x00, // EOF
        ];
        let out = decompress(&stream, 64).unwrap();
        assert_eq!(out, vec![10, 20, 30, 10, 20, 30, 40, 30, 40]);
    }

    #[test]
    fn overlapping_rle_m3_match_and_extended_length() {
        // Main: t = 1 -> literal run of 1 + 3 = 4 bytes: [0xAA, 0xBB, 0xCC, 0xDD]
        // M3 overlapping RLE: t = 32 (extended length), ext byte = 5 -> len = (31 + 5) + 2 = 38 bytes
        //   dist = 1 + (b0 >> 2) + (b1 << 6) = 3 -> b0 = 2 << 2 = 8, b1 = 0, trailing = 0
        //   copies [0xBB, 0xCC, 0xDD] repeating for 38 bytes!
        // EOF: [0x11, 0x00, 0x00]
        let stream = [1, 0xAA, 0xBB, 0xCC, 0xDD, 32, 5, 8, 0, 0x11, 0x00, 0x00];
        let out = decompress(&stream, 64).unwrap();
        let mut expected = vec![0xAA, 0xBB, 0xCC, 0xDD];
        for i in 0..38 {
            expected.push([0xBB, 0xCC, 0xDD][i % 3]);
        }
        assert_eq!(out, expected);
    }

    #[test]
    fn first_literal_run_and_m4_long_distance_match() {
        // Produce 0x4005 bytes first using an initial literal [1, 2, 3, 4] (4 bytes -> FirstLiteralRun)
        // followed by M3 repeating dist=1 (value 4) for 0x4001 bytes so total output is 0x4005 bytes.
        // Then emit a literal run of 4 bytes [9, 8, 7, 6] (-> FirstLiteralRun),
        // then test FirstLiteralRun match (t < 16 -> dist = 1 + 0x0800 + (t >> 2) + (b << 2), len = 3),
        // then test M4 match (16 <= t < 32 -> dist = 0x4000 + ((t & 8) << 11) + (b0 >> 2) + (b1 << 6)).
        let mut stream = Vec::new();
        // Initial literal run of 4 bytes: [1, 2, 3, 4]
        stream.extend_from_slice(&[17 + 4, 1, 2, 3, 4]);
        // M3 match: dist = 1 (b0=0, b1=0), count = 0x4001 = 16385 -> t + 2 = 16385 -> t = 16383
        // t = 31 + 255 * q + r -> 16383 - 31 = 16352 = 255 * 64 + 32
        stream.push(32); // M3 with t=0 -> extended length
        stream.extend(std::iter::repeat_n(0u8, 64));
        stream.push(32);
        stream.extend_from_slice(&[0x00, 0x00]); // dist = 1, trailing = 0

        // Now out.len() == 0x4005, out[0..4] == [1, 2, 3, 4], rest == 4.
        // M4 match: dist = 0x4005 -> offset beyond 0x4000 is 5 -> b0 = 5 << 2 = 20, b1 = 0, trailing = 0
        // len = 4 -> t = 4 - 2 = 2 -> header = 16 | 2 = 18
        stream.extend_from_slice(&[18, 20, 0]);

        // Now out.len() == 0x4009, last 4 bytes == [1, 2, 3, 4].
        // Emit Main literal run of 4 bytes [9, 8, 7, 6] (t = 1 -> 1 + 3 = 4 bytes -> FirstLiteralRun)
        stream.extend_from_slice(&[1, 9, 8, 7, 6]);
        // FirstLiteralRun match: t = 0, b = 0 -> dist = 1 + 0x0800 = 0x0801, len = 3 (all 4s), trailing = 0
        stream.extend_from_slice(&[0x00, 0x00]);
        // EOF
        stream.extend_from_slice(&[0x11, 0x00, 0x00]);

        let out = decompress(&stream, 0x5000).unwrap();
        assert_eq!(out.len(), 0x4005 + 4 + 4 + 3);
        assert_eq!(&out[0..4], &[1, 2, 3, 4]);
        assert_eq!(&out[0x4005..0x4009], &[1, 2, 3, 4]);
        assert_eq!(&out[0x4009..0x400D], &[9, 8, 7, 6]);
        assert_eq!(&out[0x400D..0x4010], &[4, 4, 4]);
    }

    #[test]
    fn rejects_invalid_distance_and_max_len_overflow() {
        // Initial literal [1, 2], then M2 trying dist = 5 (> out.len() == 2)
        let bad_dist = [17 + 2, 1, 2, 0x40 | (4 << 2), 0x00, 0x11, 0x00, 0x00];
        assert!(decompress(&bad_dist, 64).is_err());

        // Valid stream producing 6 bytes with max_len = 4
        let too_big = [17 + 6, 1, 2, 3, 4, 5, 6, 0x11, 0x00, 0x00];
        assert!(decompress(&too_big, 4).is_err());
    }
}
