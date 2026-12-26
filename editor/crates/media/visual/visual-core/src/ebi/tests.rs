use super::*;
use std::{path::PathBuf, time::Duration};
pub(super) struct Fixture(pub(super) PathBuf);
impl Fixture {
    pub(super) fn new(text: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "shrimply-ebi-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        let fixture = Self(path);
        fixture.write(text);
        fixture
    }
    pub(super) fn write(&self, text: &str) {
        std::fs::write(self.0.join("scene.ebi"), text).unwrap();
    }
    pub(super) fn item(&self) -> VideoItem {
        let canvas = CanvasSize {
            width: 100,
            height: 100,
        };
        let mut item = VideoItem::shape_item(canvas, Time::ZERO, Time { seconds: 10.into() });
        item.content = VideoItemContent::Ebi(Box::default());
        item.file = Asset::new(self.0.join("scene.ebi"));
        item.modifiers.clear();
        item.source_duration = Time { seconds: 1.into() };
        item
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}
impl Source {
    pub(super) fn wait_for_frame(
        &mut self,
        item: &VideoItem,
        position: Time,
        canvas: CanvasSize,
        rate: ebi_core::Fraction,
        strict: bool,
        files: Option<&ProjectSources>,
    ) -> Result<Status, String> {
        let (send, receive) = std::sync::mpsc::channel();
        self.set_waker(Some(Arc::new(move || {
            let _ = send.send(());
        })));
        let deadline = Instant::now() + PREPARATION_TIMEOUT;
        loop {
            match self.poll_in_project(
                item,
                SceneSample {
                    position,
                    inputs: Default::default(),
                },
                canvas,
                rate,
                strict,
                files,
            ) {
                Ok(Status::Loading) => receive
                    .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    .expect("Ebi preparation timed out"),
                result => {
                    self.set_waker(None);
                    return result;
                }
            }
        }
    }
}

fn ready(
    source: &mut Source,
    item: &VideoItem,
    canvas: CanvasSize,
    strict: bool,
) -> Arc<Recording> {
    match source
        .wait_for_frame(
            item,
            Time::ZERO,
            canvas,
            ebi_core::Fraction::from(30),
            strict,
            None,
        )
        .unwrap()
    {
        Status::Ready(frame) => frame,
        _ => panic!("Ebi frame not ready"),
    }
}
fn center(recording: &Recording) -> [u8; 4] {
    let frame = recording.rasterize(false).unwrap();
    frame.rgba[((frame.height / 2 * frame.width + frame.width / 2) * 4) as usize..][..4]
        .try_into()
        .unwrap()
}
fn changed(source: &Source, old: u64) -> ebi_runtime::Snapshot {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut state = source.runtime.snapshot();
    while state.revision <= old
        && state.diagnostic.is_none()
        && std::time::Instant::now() < deadline
    {
        state = source
            .runtime
            .wait_for_change(state.generation, Duration::from_millis(100));
    }
    state
}
#[test]
fn native_ebi_frames_reflow_with_editor_viewport() {
    let f = Fixture::new(
        "bg(Color(\"transparent\"))\nAnimation(children=[Box(position=[25%,0%], fill=Color(\"red\"), width=2*(2pt), height=2*(2pt), radius=\"full\", x_align=Align.Center, y_align=Align.Center)])\nwait(1s)\n",
    );
    let item = f.item();
    let mut source = Source::new(&item).unwrap();
    let small = ready(
        &mut source,
        &item,
        CanvasSize {
            width: 100,
            height: 100,
        },
        true,
    );
    let wide = ready(
        &mut source,
        &item,
        CanvasSize {
            width: 200,
            height: 100,
        },
        true,
    );
    let small = small.rasterize(false).unwrap();
    let wide = wide.rasterize(false).unwrap();
    assert!(small.png.is_empty() && wide.png.is_empty());
    assert_eq!(wide.width, 200);
    assert_eq!(small.rgba[(50 * 100 + 75) * 4 + 3], 255);
    assert_eq!(wide.rgba[(50 * 200 + 150) * 4 + 3], 255);
    assert_eq!(wide.rgba[(50 * 200 + 75) * 4 + 3], 0);
}
#[test]
fn native_ebi_reflected_inputs_are_applied_before_export() {
    let f = Fixture::new(
        "let tint=reflect(Color(\"red\"))\nAnimation(children=[Box(fill=tint, width=2*(10pt), height=2*(10pt), radius=\"full\", x_align=Align.Center, y_align=Align.Center)])\nwait(1s)\n",
    );
    let mut item = f.item();
    let VideoItemContent::Ebi(settings) = &mut item.content else {
        unreachable!()
    };
    settings
        .parameters
        .insert("scene.ebi::tint".into(), serde_json::json!("blue"));
    let mut source = Source::new(&item).unwrap();
    let frame = ready(
        &mut source,
        &item,
        CanvasSize {
            width: 100,
            height: 100,
        },
        true,
    );
    assert_eq!(center(&frame), [0, 0, 255, 255]);
}
#[test]
fn native_ebi_export_pins_one_revision_and_preview_can_resume_live() {
    let f = Fixture::new(
        "Animation(children=[Box(fill=Color(\"red\"), width=2*(10pt), height=2*(10pt), radius=\"full\", x_align=Align.Center, y_align=Align.Center)])\nwait(1s)\n",
    );
    let item = f.item();
    let mut source = Source::new(&item).unwrap();
    let canvas = CanvasSize {
        width: 100,
        height: 100,
    };
    let first = ready(&mut source, &item, canvas, true);
    let revision = source.runtime.snapshot().revision;
    f.write("Animation(children=[Box(fill=Color(\"blue\"), width=2*(10pt), height=2*(10pt), radius=\"full\", x_align=Align.Center, y_align=Align.Center)])\nwait(1s)\n");
    let next = changed(&source, revision);
    assert!(next.revision > revision);
    let pinned = ready(&mut source, &item, canvas, true);
    assert!(Arc::ptr_eq(&first, &pinned));
    let live = ready(&mut source, &item, canvas, false);
    assert_eq!(center(&live), [0, 0, 255, 255]);
}
#[test]
fn native_ebi_failed_preview_keeps_frame_but_new_export_fails() {
    let f = Fixture::new(
        "Animation(children=[Box(fill=Color(\"red\"), width=2*(10pt), height=2*(10pt), radius=\"full\", x_align=Align.Center, y_align=Align.Center)])\nwait(1s)\n",
    );
    let item = f.item();
    let mut source = Source::new(&item).unwrap();
    let canvas = CanvasSize {
        width: 100,
        height: 100,
    };
    let first = ready(&mut source, &item, canvas, true);
    let revision = source.runtime.snapshot().revision;
    f.write("let broken=(\n");
    let failed = changed(&source, revision);
    assert!(failed.diagnostic.is_some());
    let preview = ready(&mut source, &item, canvas, false);
    assert!(
        !Arc::ptr_eq(&first, &preview),
        "preview includes a reload diagnostic overlay"
    );
    assert_eq!(center(&first), center(&preview));
    assert!(source.take_error().is_some());
    assert!(
        source
            .wait_for_frame(
                &item,
                Time::ZERO,
                canvas,
                ebi_core::Fraction::from(30),
                true,
                None
            )
            .is_err()
    );
}
#[test]
fn native_ebi_reuses_same_frame_without_encoding_png() {
    let f = Fixture::new(
        "Animation(children=[Box(width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)])\nwait(1s)\n",
    );
    let item = f.item();
    let mut source = Source::new(&item).unwrap();
    let canvas = CanvasSize {
        width: 100,
        height: 100,
    };
    let a = ready(&mut source, &item, canvas, true);
    let b = ready(&mut source, &item, canvas, true);
    assert!(Arc::ptr_eq(&a, &b));
    assert!(b.rasterize(false).unwrap().png.is_empty());
}

#[test]
fn native_ebi_reflection_observations_do_not_publish_strict_export_sessions() {
    let f = Fixture::new(
        "let color1=reflect(Color(\"red\"),label=\"Display Color\",key=\"theme.accent\")\nAnimation(children=[Box(fill=color1, width=2*(32pt), height=2*(32pt), radius=\"full\", x_align=Align.Center, y_align=Align.Center)])\nwait(1s)",
    );
    let item = f.item();
    let canvas = CanvasSize {
        width: 100,
        height: 100,
    };
    let mut source = Source::with_viewport(
        &item,
        Viewport {
            width: 100,
            height: 100,
            ..Default::default()
        },
    )
    .unwrap();
    ready(&mut source, &item, canvas, true);
    assert!(reflection::observation(item.id, item.file.path()).is_none());
    ready(&mut source, &item, canvas, false);
    let state = reflection::observation(item.id, item.file.path())
        .unwrap()
        .snapshot();
    let prepared = state.prepared.unwrap();
    assert_eq!(prepared.reflected[0].key, "theme.accent");
    assert_eq!(prepared.reflected[0].label, "Display Color");
    assert_eq!(prepared.reflected[0].name, "color1");
    assert_eq!(prepared.reflected[0].source, "scene.ebi");
}

#[test]
fn native_ebi_reflection_patches_validate_aliases_and_distinguish_null_from_reset() {
    let f = Fixture::new(
        "let optional:Option<Number>=reflect(Some(2))\nlet count=reflect(1)\nwait(1s)",
    );
    let mut item = f.item();
    let VideoItemContent::Ebi(settings) = &mut item.content else {
        unreachable!()
    };
    settings
        .parameters
        .insert("scene.ebi::count".into(), serde_json::json!(7));
    let state = reflection::inspect(
        &item,
        Viewport::default(),
        &std::sync::atomic::AtomicBool::new(false),
        reflection::Inspection::Values,
    )
    .unwrap();
    let prepared = state.prepared.unwrap();
    assert!(
        reflection::patch(
            &mut item,
            &prepared,
            &BTreeMap::from([
                ("scene.ebi::optional".into(), serde_json::Value::Null),
                ("scene.ebi::count".into(), serde_json::json!(3))
            ]),
            &[]
        )
        .unwrap()
    );
    let VideoItemContent::Ebi(settings) = &item.content else {
        panic!()
    };
    assert_eq!(
        settings.parameters["scene.ebi::optional"],
        serde_json::Value::Null
    );
    assert!(!settings.parameters.contains_key("optional"));
    let before = settings.parameters.clone();
    assert!(
        !reflection::patch(&mut item, &prepared, &before, &[]).unwrap(),
        "identical overrides must not create undo entries or reload jobs"
    );
    assert!(
        reflection::patch(
            &mut item,
            &prepared,
            &BTreeMap::from([
                ("scene.ebi::count".into(), serde_json::json!(4)),
                ("scene.ebi::optional".into(), serde_json::json!("bad"))
            ]),
            &[]
        )
        .is_err()
    );
    let VideoItemContent::Ebi(settings) = &item.content else {
        panic!()
    };
    assert_eq!(
        before, settings.parameters,
        "invalid batch must not partially update controls"
    );
    let effective = reflection::effective_inputs(&prepared, &settings.parameters).unwrap();
    assert!(matches!(
        effective
            .iter()
            .find(|v| v.name == "optional")
            .unwrap()
            .value,
        reflection::Value::None
    ));
    assert!(
        reflection::patch(
            &mut item,
            &prepared,
            &BTreeMap::new(),
            &["scene.ebi::optional".into()]
        )
        .unwrap()
    );
    let VideoItemContent::Ebi(settings) = &item.content else {
        panic!()
    };
    assert!(!settings.parameters.contains_key("scene.ebi::optional"));
    assert!(
        reflection::patch(
            &mut item,
            &prepared,
            &BTreeMap::new(),
            &["scene.ebi::count".into()]
        )
        .unwrap()
    );
    let VideoItemContent::Ebi(settings) = &item.content else {
        unreachable!()
    };
    let effective = reflection::effective_inputs(&prepared, &settings.parameters).unwrap();
    let count = effective
        .iter()
        .find(|input| input.name == "count")
        .unwrap();
    assert!(
        matches!(count.value,reflection::Value::Number(value) if value.value==1.into()),
        "reset must show the declaration default before runtime re-preparation, not the last applied override"
    );
}

#[test]
fn native_ebi_reflection_discovery_prepares_off_playhead_and_stops_without_ui_join() {
    let f = Fixture::new(
        "let color1=reflect(Color(\"red\"))\nrepeat 100000 {let calculation=1+2}\nwait(1s)",
    );
    let item = f.item();
    let discovery = reflection::Discovery::new(&item, Viewport::default()).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    let observation = loop {
        if let Some(observation) = discovery.observation().unwrap() {
            break observation;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    };
    assert!(observation.snapshot().preparing);
    let started = std::time::Instant::now();
    drop(discovery);
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "inspector teardown joined native preparation"
    );
}

#[test]
#[ignore = "manual benchmark"]
fn native_ebi_reflection_benchmark() {
    use std::hint::black_box;
    let mut script = (0..64)
        .map(|index| format!("let field_{index}=reflect({index})\n"))
        .collect::<String>();
    script.push_str("Animation(children=[Box(width=2*(32pt), height=2*(32pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)])\nwait(1s)\n");
    let fixture = Fixture::new(&script);
    let mut item = fixture.item();
    let mut source = Source::new(&item).unwrap();
    let canvas = CanvasSize {
        width: 100,
        height: 100,
    };
    ready(&mut source, &item, canvas, true);
    ready(&mut source, &item, canvas, false);
    let observation = reflection::observation(item.id, item.file.path()).unwrap();
    let prepared = observation.snapshot().prepared.unwrap();
    let samples = 100_000;
    let started = std::time::Instant::now();
    for _ in 0..samples {
        black_box(observation.snapshot());
    }
    println!(
        "reflection observation snapshot: {:.1} ns/op ({samples} iterations)",
        started.elapsed().as_nanos() as f64 / f64::from(samples)
    );
    let started = std::time::Instant::now();
    for _ in 0..samples {
        black_box(reflection::observation(item.id, item.file.path()).unwrap());
    }
    println!(
        "reflection published-source lookup: {:.1} ns/op ({samples} iterations)",
        started.elapsed().as_nanos() as f64 / f64::from(samples)
    );
    let samples = 1_000;
    let started = std::time::Instant::now();
    for index in 0..samples {
        black_box(
            reflection::set(
                &mut item,
                &prepared,
                "field_32",
                Some(serde_json::json!(index)),
            )
            .unwrap(),
        );
    }
    println!(
        "reflection typed single-input patch / 64 inputs: {:.1} us/op ({samples} iterations)",
        started.elapsed().as_micros() as f64 / f64::from(samples)
    );
    let VideoItemContent::Ebi(settings) = &item.content else {
        unreachable!()
    };
    let started = std::time::Instant::now();
    for _ in 0..samples {
        black_box(reflection::effective_inputs(&prepared, &settings.parameters).unwrap());
    }
    println!(
        "reflection effective 64-input schema: {:.1} us/op ({samples} iterations)",
        started.elapsed().as_micros() as f64 / f64::from(samples)
    );
}

#[test]
fn native_ebi_reflection_inspection_rejects_stale_published_schema() {
    let fixture = Fixture::new("let first=reflect(1)\nwait(1s)");
    let item = fixture.item();
    let mut source = Source::new(&item).unwrap();
    let canvas = CanvasSize {
        width: 100,
        height: 100,
    };
    ready(&mut source, &item, canvas, true);
    ready(&mut source, &item, canvas, false);
    fixture.write("let second=reflect(2)\nwait(1s)");
    let state = reflection::inspect(
        &item,
        Viewport::default(),
        &std::sync::atomic::AtomicBool::new(false),
        reflection::Inspection::Values,
    )
    .unwrap();
    let prepared = state.prepared.expect("fresh reflected metadata");
    assert_eq!(prepared.reflected[0].name, "second");
    assert!(prepared.reflected.iter().all(|input| input.name != "first"));
}

#[test]
fn native_ebi_reflection_cold_invalid_overrides_can_be_reset() {
    let fixture = Fixture::new("let count=reflect(1)\nwait(1s)");
    let mut item = fixture.item();
    let VideoItemContent::Ebi(settings) = &mut item.content else {
        unreachable!()
    };
    settings.parameters.insert(
        "scene.ebi::count".into(),
        serde_json::json!("invalid count"),
    );
    assert!(reflection::observation(item.id, item.file.path()).is_none());
    let state = reflection::inspect(
        &item,
        Viewport::default(),
        &std::sync::atomic::AtomicBool::new(false),
        reflection::Inspection::Schema,
    )
    .unwrap();
    assert_eq!(
        state
            .diagnostic
            .as_ref()
            .expect("retain invalid override diagnostic")
            .code,
        "S302"
    );
    let prepared = state
        .prepared
        .expect("default schema must remain available for typed repair");
    assert_eq!(prepared.reflected[0].name, "count");
    assert!(
        reflection::patch(
            &mut item,
            &prepared,
            &BTreeMap::new(),
            &["scene.ebi::count".into()]
        )
        .unwrap()
    );
    let VideoItemContent::Ebi(settings) = &item.content else {
        unreachable!()
    };
    assert!(settings.parameters.is_empty());
    let state = reflection::inspect(
        &item,
        Viewport::default(),
        &std::sync::atomic::AtomicBool::new(false),
        reflection::Inspection::Values,
    )
    .unwrap();
    assert!(state.diagnostic.is_none());
}

#[test]
fn native_ebi_reflection_sets_reuse_source_schema_but_gets_refresh_dependent_defaults() {
    let fixture = Fixture::new("let count=reflect(1)\nlet derived=reflect(count+1)\nwait(1s)");
    let mut item = fixture.item();
    let mut source = Source::new(&item).unwrap();
    let canvas = CanvasSize {
        width: 100,
        height: 100,
    };
    ready(&mut source, &item, canvas, true);
    ready(&mut source, &item, canvas, false);
    let previous = reflection::observation(item.id, item.file.path())
        .unwrap()
        .snapshot()
        .prepared
        .unwrap();
    let VideoItemContent::Ebi(settings) = &mut item.content else {
        unreachable!()
    };
    settings
        .parameters
        .insert("scene.ebi::count".into(), serde_json::json!(9));
    let viewport = Viewport {
        width: 100,
        height: 100,
        ..Default::default()
    };
    let canceled = std::sync::atomic::AtomicBool::new(false);
    let schema = reflection::inspect(
        &item,
        viewport.clone(),
        &canceled,
        reflection::Inspection::Schema,
    )
    .unwrap()
    .prepared
    .unwrap();
    assert!(
        Arc::ptr_eq(&previous, &schema),
        "rapid sets must reuse verified source schema without cold preparation"
    );
    let values = reflection::inspect(&item, viewport, &canceled, reflection::Inspection::Values)
        .unwrap()
        .prepared
        .unwrap();
    let derived = values
        .reflected
        .iter()
        .find(|input| input.name == "derived")
        .unwrap();
    assert!(
        matches!(derived.default,reflection::Value::Number(value) if value.value==10.into()),
        "get must compute dependent defaults for current input values"
    );
}

#[test]
fn native_ebi_element_inspection_uses_published_state_and_invalidates_on_reload() {
    let fixture = Fixture::new(
        "let marker=Box(width=2*(10pt), height=2*(10pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nAnimation(children=[marker])\nwait(1s)\n",
    );
    let item = fixture.item();
    let canvas = CanvasSize {
        width: 100,
        height: 100,
    };
    let mut source = Source::new(&item).unwrap();
    ready(&mut source, &item, canvas, true);
    ready(&mut source, &item, canvas, false);
    let presented = source.inspection().unwrap();
    let result = inspection::request(inspection::Request {
        source: presented.clone(),
        item: item.clone(),
        position: Time::ZERO,
        canvas,
        rate: 30.into(),
        point: [50., 50.],
        tolerance_px: 2.,
    })
    .unwrap()
    .recv_timeout(Duration::from_secs(5))
    .unwrap()
    .unwrap()
    .unwrap();
    assert_eq!(result.id, "marker");
    assert_eq!(result.kind, "Box");
    let origin = result.creation.as_ref().expect("constructor origin");
    assert_eq!(origin.path, fixture.0.join("scene.ebi"));
    assert_eq!(origin.line, 1);
    assert_eq!(
        origin.line_text.as_ref(),
        "let marker=Box(width=2*(10pt), height=2*(10pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)"
    );
    assert!(inspection::is_current(&result));
    assert!(inspection::matches_frame(&result, &presented));
    let track_id = uuid::Uuid::new_v4();
    let address = |parent| shrimply_project_document::project::ItemAddress::Video {
        sequence_path: vec![parent],
        track_id,
        item_id: item.id,
    };
    let first = address(uuid::Uuid::new_v4());
    let second = address(uuid::Uuid::new_v4());
    let later = inspection::FrameSource::new(
        &item,
        source.runtime.snapshot().prepared.unwrap(),
        ebi_core::Fraction::new(1u64, 2u64),
        source.viewport.clone(),
        presented.recording.clone(),
        &source.observation,
    );
    let mut instances = inspection::FrameSources::default();
    instances.insert(first.clone(), presented.clone());
    instances.insert(first.clone(), presented.clone());
    instances.insert(second.clone(), later.clone());
    assert!(Arc::ptr_eq(instances.get(&first).unwrap(), &presented));
    assert!(Arc::ptr_eq(instances.get(&second).unwrap(), &later));
    instances.insert(first.clone(), later);
    instances.insert(first.clone(), presented.clone());
    assert!(
        instances.get(&first).is_none(),
        "conflicting samples of one instance must never silently overwrite the displayed token"
    );
    assert!(
        instances.get(&second).is_some(),
        "distinct nested instance with same item UUID stays inspectable"
    );
    let revision = source.runtime.snapshot().revision;
    fixture.write("let marker=Box(width=2*(20pt), height=2*(20pt), radius=\"full\", fill=Color(\"light1\"), x_align=Align.Center, y_align=Align.Center)\nAnimation(children=[marker])\nwait(1s)\n");
    assert!(changed(&source, revision).revision > revision);
    assert!(!inspection::is_current(&result));
    // A completed reload must never pick its newer geometry over older displayed pixels.
    let stale = inspection::request(inspection::Request {
        source: presented,
        item: item.clone(),
        position: Time::ZERO,
        canvas,
        rate: 30.into(),
        point: [50., 50.],
        tolerance_px: 2.,
    })
    .unwrap()
    .recv_timeout(Duration::from_secs(5))
    .unwrap();
    assert!(matches!(stale,Err(error) if error.contains("source changed")));
}

#[test]
fn native_ebi_inspection_maps_lazy_code_glyphs_to_their_constructor_owner() {
    // Use a system family so this hit test never triggers font downloads or a
    // subsequent font revision while the inspection worker is reading the frame.
    let script = r#"bg(Color("transparent"))
mut count=1
sig source="x = {count}"
let view=Code(code=source,lang="python",font=Font(["ui-monospace"]),font_size=12pt,line_numbers=false)
Animation(children=[view])
wait(1s)
animate(count,to=2,duration=0s)
wait(1s)
"#;
    let fixture = Fixture::new(script);
    let mut item = fixture.item();
    item.source_duration = Time { seconds: 2.into() };
    let canvas = CanvasSize {
        width: 100,
        height: 100,
    };
    let mut source = Source::new(&item).unwrap();
    ready(&mut source, &item, canvas, true);
    let position = Time { seconds: 1.into() };
    let Status::Ready(recording) = source
        .poll(&item, position, canvas, 30.into(), false)
        .unwrap()
    else {
        panic!("signal code frame should be ready");
    };
    let frame = recording.rasterize(false).unwrap();
    let (pixel, color) = frame
        .rgba
        .chunks_exact(4)
        .enumerate()
        .max_by_key(|(_, pixel)| pixel[3])
        .expect("nonempty frame");
    assert_ne!(color[3], 0, "visible native code glyph");
    let hit = inspection::request(inspection::Request {
        source: source.inspection().unwrap(),
        item,
        position,
        canvas,
        rate: 30.into(),
        point: [
            (pixel % frame.width as usize) as f32 + 0.5,
            (pixel / frame.width as usize) as f32 + 0.5,
        ],
        tolerance_px: 0.,
    })
    .unwrap()
    .recv_timeout(Duration::from_secs(5))
    .unwrap()
    .unwrap()
    .unwrap();
    assert!(hit.id.contains("/@live/"));
    assert_eq!(hit.source_element.as_deref(), Some("view"));
    assert_eq!(hit.creation.as_ref().unwrap().line, 4);
    assert_eq!(
        hit.creation.as_ref().unwrap().line_text.as_ref(),
        script.lines().nth(3).unwrap()
    );
}

#[test]
fn indefinite_source_and_inspection_share_an_unclamped_extendable_clock() {
    let fixture = Fixture::new("wait(forever)");
    let mut item = fixture.item();
    let mut sources = ebi_runtime::ebi_lang::MemorySources::default();
    sources.insert("main.ebi", "wait(forever)");
    let mut engine = ebi_runtime::ebi_lang::Engine::default();
    engine.available_duration = Some(1.into());
    let prepared = engine
        .prepare("main.ebi", &sources, &Default::default())
        .unwrap();
    assert!(!prepared.animation.indefinite);
    assert_eq!(prepared.natural_extent(), ebi_core::plan::Extent::Infinite);
    assert_eq!(
        sample_time(&item, Time { seconds: 20.into() }, &prepared),
        Some(20.into())
    );
    item.repeat_strategy = shrimply_project_document::project::RepeatStrategy::Repeat;
    assert_eq!(
        sample_time(&item, Time { seconds: 20.into() }, &prepared),
        Some(20.into())
    );
    sources.insert("main.ebi", "wait(1s)");
    let bounded = engine
        .prepare("main.ebi", &sources, &Default::default())
        .unwrap();
    assert_eq!(
        sample_time(&item, Time { seconds: 20.into() }, &bounded),
        Some(1.into())
    );
}
