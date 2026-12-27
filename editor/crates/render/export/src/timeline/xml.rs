use super::{Timeline, math};
use panko_core::time_from_signed_frame;
use quick_xml::escape::escape;
use std::fmt::Write;

const HEADER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>"#;

impl Timeline<'_> {
    fn duration(&self) -> i64 {
        self.tracks
            .iter()
            .filter_map(|track| track.clips.last())
            .map(|clip| clip.cut.end)
            .max()
            .unwrap()
    }
}

pub(super) fn fcpxml(timeline: &Timeline<'_>) -> Result<String, String> {
    let project = timeline.project;
    let seconds = |frame| {
        time_from_signed_frame(frame, project.fps)
            .map(|t| format!("{}s", t.seconds))
            .ok_or("FCPXML time is out of range.")
    };
    let size = project.canvas_size;
    let mut xml = format!(
        r#"{HEADER}
<!DOCTYPE fcpxml>
<fcpxml version="1.10">
<resources>
<format id="sequenceFormat" frameDuration="{}" width="{}" height="{}"/>
"#,
        seconds(1)?,
        size.width,
        size.height
    );
    for (id, source) in timeline.sources.iter().enumerate() {
        writeln!(xml, r#"<asset id="r{id}" name="{}" start="0s" duration="{}" hasVideo="{}" hasAudio="{}"><media-rep kind="original-media" src="{}"/></asset>"#,
            escape(source.name), seconds(source.duration)?, u8::from(source.video), u8::from(source.audio), escape(source.url.as_str())).unwrap();
    }
    // A single gap anchors all lanes in sequence time, including clips spanning cuts below.
    let duration = seconds(timeline.duration())?;
    writeln!(
        xml,
        r#"</resources>
<project name="{}"><sequence format="sequenceFormat" duration="{duration}" tcStart="0s">
<spine><gap start="0s" offset="0s" duration="{duration}">"#,
        escape(&project.name)
    )
    .unwrap();
    let mut video = 0;
    let mut audio = timeline.tracks.iter().filter(|t| !t.video).count();
    for track in &timeline.tracks {
        let (lane, component) = if track.video {
            video += 1;
            (video.to_string(), "video")
        } else {
            let lane = format!("-{audio}");
            audio -= 1;
            (lane, "audio")
        };
        for clip in &track.clips {
            let cut = &clip.cut;
            writeln!(xml, r#"<asset-clip ref="r{}" name="{}" lane="{lane}" srcEnable="{component}" offset="{}" start="{}" duration="{}" enabled="{}"/>"#,
                clip.source, escape(timeline.sources[clip.source].name), seconds(cut.start)?,
                seconds(cut.source_in)?, seconds(cut.end - cut.start)?, u8::from(track.enabled && clip.enabled)).unwrap();
        }
    }
    xml.push_str("</gap></spine></sequence></project>\n</fcpxml>\n");
    Ok(xml)
}

pub(super) fn xmeml(timeline: &Timeline<'_>) -> Result<String, String> {
    let project = timeline.project;
    let boolean = |b| if b { "TRUE" } else { "FALSE" };
    let (timebase, ntsc) = math::timebase(project.fps)?;
    let rate = format!(
        "<rate><timebase>{timebase}</timebase><ntsc>{}</ntsc></rate>",
        boolean(ntsc)
    );
    let size = project.canvas_size;
    let mut xml = format!(
        r#"{HEADER}
<!DOCTYPE xmeml>
<xmeml version="5">
<sequence><name>{}</name><duration>{}</duration>{rate}
<media><video>
<format><samplecharacteristics>{rate}<width>{}</width><height>{}</height><pixelaspectratio>square</pixelaspectratio><fielddominance>none</fielddominance></samplecharacteristics></format>
"#,
        escape(&project.name),
        timeline.duration(),
        size.width,
        size.height
    );
    let mut defined = vec![false; timeline.sources.len()];
    let mut id = 0;
    for kind in ["video", "audio"] {
        if kind == "audio" {
            xml.push_str("</video>\n<audio>\n");
        }
        for track in timeline
            .tracks
            .iter()
            .filter(|track| track.video == (kind == "video"))
        {
            writeln!(xml, "<track><enabled>{}</enabled>", boolean(track.enabled)).unwrap();
            for clip in &track.clips {
                id += 1;
                let cut = &clip.cut;
                let file = clip.source;
                let source = &timeline.sources[file];
                let name = escape(source.name);
                writeln!(xml, r#"<clipitem id="clip-{id}"><name>{name}</name><enabled>{}</enabled><duration>{}</duration>{rate}
<start>{}</start><end>{}</end><in>{}</in><out>{}</out>"#,
                    boolean(clip.enabled), source.duration, cut.start, cut.end, cut.source_in, cut.source_out).unwrap();
                if defined[file] {
                    writeln!(xml, r#"<file id="file-{file}"/>"#).unwrap();
                } else {
                    defined[file] = true;
                    writeln!(xml, r#"<file id="file-{file}"><name>{name}</name><pathurl>{}</pathurl>{rate}<duration>{}</duration><media>{}{}</media></file>"#,
                        escape(source.url.as_str()), source.duration, if source.video {"<video/>"} else {""}, if source.audio {"<audio/>"} else {""}).unwrap();
                }
                writeln!(xml, "<sourcetrack><mediatype>{kind}</mediatype><trackindex>{}</trackindex></sourcetrack></clipitem>", u64::from(clip.stream) + 1).unwrap();
            }
            xml.push_str("</track>\n");
        }
    }
    xml.push_str("</audio></media></sequence>\n</xmeml>\n");
    Ok(xml)
}
