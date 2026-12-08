use std::{io::{self, Read, Write}, sync::Arc, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
use shrimply_video_recording::{live_preview::{CapturedFrame, PixelFormat}, live_stream::{LiveEncodedPacket, LiveVideoDecoder, LiveVideoEncoder}};

fn fixture(format: PixelFormat, phase: usize) -> CapturedFrame {
    let (width, height) = (3840_u32, 2160_u32);
    let stride = width as usize * 4 + 64;
    let mut pixels = vec![0; stride * height as usize];
    for (y, row) in pixels.chunks_exact_mut(stride).enumerate() {
        for (x, pixel) in row[..width as usize * 4].as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let alpha = if format == PixelFormat::Bgrx { 255 } else { [0, 128, 255][x / 1280] };
            let scale = |value: u8| if format == PixelFormat::BgraPremultiplied { (u16::from(value) * u16::from(alpha) / 255) as u8 } else { value };
            *pixel = [scale(((x + phase * 11) & 127) as u8), scale(((y + phase * 23) & 127) as u8), scale(220), alpha];
        }
    }
    CapturedFrame::Pixels { width, height, display_size: (width, height), stride: -(stride as i32), format, bytes: Arc::from(pixels) }
}

fn now_us() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_micros() as u64 }
fn decode_sample(packet: &LiveEncodedPacket, alpha: bool) {
    let mut decoder = LiveVideoDecoder::new(packet.codec, (packet.width, packet.height)).unwrap();
    let (_, _, rgba) = decoder.decode(&packet.data, &packet.alpha_zlib, packet.keyframe, packet.pts_us).unwrap().expect("first live keyframe must decode immediately");
    let (w, h) = (packet.width as usize, packet.height as usize);
    let sample = |x| rgba[(h/2*w+x)*4+3];
    assert_eq!([sample(w/8),sample(w*5/6)], if alpha {[0,255]} else {[255,255]});
    assert!(u8::abs_diff(sample(w/2),if alpha {128} else {255}) <= 1);
    let channel = (h/2*w+w*5/6)*4;
    assert!(rgba[channel].max(rgba[channel+2]) > 150);
}

fn benchmark(hardware: bool) {
    for (width, height) in [(1280,720),(1920,1080)] {
        for format in [PixelFormat::Bgrx, PixelFormat::BgraPremultiplied, PixelFormat::Rgba] {
            let mut encoder = LiveVideoEncoder::new(width,height,Some(60),hardware).unwrap();
            assert_eq!(encoder.uses_hardware(), hardware);
            let source = fixture(format,0);
            let mut timings = Vec::new();
            let mut count = 0;
            for index in 0..100 {
                let start = Instant::now();
                let packets = encoder.encode_frame(&source,index*16_667,false).unwrap();
                if index >= 10 { timings.push(start.elapsed().as_secs_f64()*1000.0); }
                for packet in packets {
                    assert_eq!((packet.width,packet.height),(width,height));
                    if count == 0 { decode_sample(&packet,format!=PixelFormat::Bgrx); }
                    count += 1;
                }
            }
            assert_eq!(count,100);
            timings.sort_by(f64::total_cmp);
            println!("{width}x{height} {format:?} hardware={hardware}: {count} packets p50={:.3} ms p95={:.3} ms",timings[timings.len()/2],timings[timings.len()*95/100]);
        }
    }
}

fn write_packet(out: &mut impl Write, p: &LiveEncodedPacket, captured: u64) -> io::Result<()> {
    for part in [p.pts_us,captured,now_us()] { out.write_all(&part.to_le_bytes())?; }
    for part in [p.width,p.height,p.data.len() as u32,p.alpha_zlib.len() as u32,(u32::from(p.keyframe)<<8)|u32::from(p.codec.wire_id())] { out.write_all(&part.to_le_bytes())?; }
    out.write_all(&p.data)?;
    out.write_all(&p.alpha_zlib)?;
    out.flush()
}

fn publish(width: u32, height: u32, output_format: PixelFormat) {
    let frames: Vec<_> = (0..4).map(|phase| fixture(output_format, phase)).collect();
    let mut encoder = LiveVideoEncoder::new(width,height,Some(60),true).unwrap();
    assert!(encoder.uses_hardware());
    let mut output = io::BufWriter::new(io::stdout().lock());
    let start = Instant::now();
    for index in 0..600 {
        let target = start + Duration::from_nanos(index*1_000_000_000/60);
        std::thread::sleep(target.saturating_duration_since(Instant::now()));
        let captured = now_us();
        for packet in encoder.encode_frame(&frames[index as usize % 4],index*16_667,false).unwrap() {
            assert_eq!((packet.width,packet.height),(width,height));
            write_packet(&mut output,&packet,captured).unwrap();
        }
    }
}

fn receive(width: u32, height: u32) {
    let mut input=io::stdin().lock(); let mut out=io::stdout().lock();
    let mut decoder = None;
    loop {
        let mut header=[0_u8;44];
        if let Err(error)=input.read_exact(&mut header) {
            if error.kind()==io::ErrorKind::UnexpectedEof { return; }
            panic!("{error}");
        }
        let capture=u64::from_le_bytes(header[8..16].try_into().unwrap());
        let pts=u64::from_le_bytes(header[..8].try_into().unwrap());
        let data_len=u32::from_le_bytes(header[32..36].try_into().unwrap()) as usize;
        let alpha_len=u32::from_le_bytes(header[36..40].try_into().unwrap()) as usize;
        let flags=u32::from_le_bytes(header[40..44].try_into().unwrap());
        let dec=decoder.get_or_insert_with(||LiveVideoDecoder::new(shrimply_video_recording::live_stream::LiveVideoCodec::from_wire_id(flags as u8).unwrap(),(width,height)).unwrap());
        let mut data=vec![0;data_len]; let mut alpha=vec![0;alpha_len];
        input.read_exact(&mut data).unwrap(); input.read_exact(&mut alpha).unwrap();
        if let Some((w,h,rgba))=dec.decode(&data,&alpha,flags>>8!=0,pts).unwrap() {
            assert_eq!((w,h),(width,height));
            let w=w as usize; let h=h as usize;
            let sample=|x|rgba[(h/2*w+x)*4+3];
            assert_eq!([sample(w/8),sample(5*w/6)],if alpha_len>0 {[0,255]} else {[255,255]});
            let decoded=now_us();
            for part in [pts,capture,decoded] { out.write_all(&part.to_le_bytes()).unwrap(); }
            out.flush().unwrap();
        }
    }
}

fn main() {
    let args:Vec<_>=std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--wire")=>publish(args[2].parse().unwrap(),args[3].parse().unwrap(),if args.get(4).is_some(){PixelFormat::BgraPremultiplied}else{PixelFormat::Bgrx}),
        Some("--decode")=>receive(args[2].parse().unwrap(),args[3].parse().unwrap()),
        _=>benchmark(args.get(1).is_some_and(|x|x=="--hardware")),
    }
}
