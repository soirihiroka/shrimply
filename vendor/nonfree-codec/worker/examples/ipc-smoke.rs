use std::{io::{Read, Write}, process::{Command, Stdio}};
use shrimply_codec_ipc::{NodeBuilder, VideoInfo, VideoService, video_channel};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let name = format!("shrimply-codec-smoke-{}", std::process::id());
    let node = NodeBuilder::new().create::<VideoService>()?;
    let channel = video_channel(&node, &name)?;
    let subscriber = channel.subscriber_builder().create()?;
    let mut worker = Command::new(std::env::args_os().nth(1).unwrap()).arg(name).arg("braw").arg("synthetic.braw")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut input = worker.stdin.take().unwrap();
    let mut output = worker.stdout.take().unwrap();
    let info = VideoInfo::read(&mut output)?;
    assert_eq!((info.width, info.height, info.frames), (2, 2, 3));
    let mut retained = Vec::new();
    for index in [2_u64, 0, 1] {
        input.write_all(&index.to_le_bytes())?;
        let mut ready = [0]; output.read_exact(&mut ready)?;
        assert_eq!(ready, [1]);
        let sample = subscriber.receive()?.expect("frame");
        assert_eq!(&sample.payload()[..24], &[index as u8; 24]); assert_eq!(&sample.payload()[24..], &[0; 64]);
        retained.push(sample);
    }
    drop(input);
    assert!(worker.wait()?.success());
    assert_eq!(&retained[0].payload()[..24], &[2; 24]);
    std::thread::spawn(move || drop(retained)).join().unwrap();
    Ok(())
}
