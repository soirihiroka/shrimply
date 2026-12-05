use ffmpeg_next::format::Pixel;
use ika_video::{DecodeOutcome, VideoDecoderSession};
use shrimply_asset::Asset;
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let input = PathBuf::from(args.next().ok_or("expected clip path")?);
    let output = args.next().map(PathBuf::from);
    let source = Asset::new(input).snapshot()?;
    let mut session =
        VideoDecoderSession::open(&source, 0, |_| panic!("expected vendor worker"), None)?;
    let (width, height) = session.dimensions();
    println!(
        "{width}x{height}, {} fps, duration {:?}",
        session.frame_rate(),
        session.duration()
    );
    let mut frames = Vec::new();
    for index in [0, 2, 0] {
        let DecodeOutcome::Frame(Some((time, frame))) =
            session.frame_by_index(index, [None, None])?
        else {
            return Err("expected decoded vendor frame".into());
        };
        assert_eq!(time.as_frame(session.frame_rate()), index);
        assert_eq!(frame.native().format(), Pixel::RGB48LE);
        assert_eq!(
            (frame.native().width(), frame.native().height()),
            (width, height)
        );
        frames.push(frame);
    }
    drop(session);
    std::thread::spawn(move || {
        let bytes = width as usize * height as usize * 6;
        for (number, frame) in frames.iter().enumerate() {
            let pixels = &frame.native().data(0)[..bytes];
            if let Some(output) = &output {
                fs::write(output.join(format!("frame-{number}.rgb48")), pixels)
                    .expect("write decoded frame for comparison");
            } else {
                assert_eq!(bytes, 24);
                assert!(pixels.iter().all(|&pixel| pixel == [0, 2, 0][number]));
            }
        }
    })
    .join()
    .expect("retained frames must survive session shutdown");
    Ok(())
}
