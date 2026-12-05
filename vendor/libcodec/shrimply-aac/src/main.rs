// SPDX-License-Identifier: LGPL-3.0-or-later

//! Standalone AAC-LC encoding from stereo little-endian float PCM to ADTS.
use std::{
    env,
    fs::File,
    io::{self, BufReader, BufWriter, Read, Write},
};

use shrimply_aac::{Encoder, FRAME_SAMPLES};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let [input, output, rate, bitrate] = env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "Expected input.f32 output.aac sample-rate bit-rate")?;
    let mut encoder = Encoder::new(rate.parse()?, bitrate.parse()?)?;
    let rate_index = (encoder.configuration()[0] & 7) << 1 | encoder.configuration()[1] >> 7;
    let mut input = BufReader::new(File::open(input)?);
    let mut output = BufWriter::new(File::create(output)?);
    let mut pcm = Vec::with_capacity(FRAME_SAMPLES * 8);
    let mut any_samples = false;
    loop {
        pcm.clear();
        input
            .by_ref()
            .take((FRAME_SAMPLES * 8) as u64)
            .read_to_end(&mut pcm)?;
        if pcm.is_empty() {
            if !any_samples {
                return Err("Expected nonempty stereo f32le PCM".into());
            }
            break;
        }
        any_samples = true;
        let (stereo, trailing) = pcm.as_chunks::<8>();
        if !trailing.is_empty() {
            return Err("Incomplete stereo f32le PCM sample".into());
        }
        let mut block = [[0.0; 2]; FRAME_SAMPLES];
        for (frame, bytes) in block.iter_mut().zip(stereo) {
            *frame = std::array::from_fn(|channel| {
                let offset = channel * 4;
                f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
            });
        }
        encode_adts(&mut encoder, &block, rate_index, &mut output)?;
    }
    for _ in 0..2 {
        encode_adts(
            &mut encoder,
            &[[0.0; 2]; FRAME_SAMPLES],
            rate_index,
            &mut output,
        )?;
    }
    output.flush()?;
    Ok(())
}

fn encode_adts(
    encoder: &mut Encoder,
    samples: &[[f32; 2]; FRAME_SAMPLES],
    rate_index: u8,
    output: &mut impl Write,
) -> io::Result<()> {
    let Some(packet) = encoder.encode(samples) else {
        return Ok(());
    };
    let length = packet.len() + 7;
    output.write_all(&[
        0xff,
        0xf1,
        0x40 | (rate_index << 2),    // AAC-LC.
        0x80 | (length >> 11) as u8, // Stereo.
        (length >> 3) as u8,
        ((length & 7) as u8) << 5 | 0x1f,
        0xfc,
    ])?;
    output.write_all(&packet)
}
