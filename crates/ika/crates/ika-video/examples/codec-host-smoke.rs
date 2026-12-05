use ika_video::{DecoderBackend, DecodeOutcome, VideoDecoderSession};
use shrimply_asset::Asset;
fn main() -> Result<(), String> {
    let source = Asset::new(std::env::args_os().nth(1).unwrap()).snapshot()?;
    let mut session = VideoDecoderSession::open(&source, 0, |_| Ok(DecoderBackend::Software), None)?;
    assert_eq!(session.dimensions(), (2, 2));
    let DecodeOutcome::Frame(Some((_, frame))) = session.frame_by_index(2, [None, None])? else {
        panic!("expected decoded video frame");
    };
    drop(session);
    assert_eq!(frame.native().format(), ffmpeg_next::format::Pixel::RGB48LE);
    assert_eq!(&frame.native().data(0)[..24], &[2; 24]);
    Ok(())
}
