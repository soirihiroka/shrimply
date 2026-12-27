use super::*;
use shrimply_project_document::{ClipMarker, CommentColor, CommentItem, CommentTrack};

// Kdenlive's MarkerListModel::toJson stores pos and duration in project frames.
// Categories are stored separately as {index, comment, color} in the main bin.
const LEGACY_COLORS: [CommentColor; 9] = [
    CommentColor::Purple,
    CommentColor::Blue,
    CommentColor::Green,
    CommentColor::Green,
    CommentColor::Yellow,
    CommentColor::Yellow,
    CommentColor::Orange,
    CommentColor::Orange,
    CommentColor::Red,
];

pub(super) fn marker_colors(
    main_bin: Element<'_>,
) -> Result<HashMap<i64, CommentColor>, ImportError> {
    let mut colors = HashMap::new();
    if let Some(data) = main_bin
        .property("kdenlive:docproperties.guidesCategories")
        .filter(|data| !data.trim().is_empty())
    {
        for category in serde_json::from_str::<Vec<Value>>(data)? {
            let index = category
                .get("index")
                .and_then(Value::as_i64)
                .ok_or_else(|| invalid("marker category has no integer index"))?;
            let hex = category
                .get("color")
                .and_then(Value::as_str)
                .and_then(|color| color.strip_prefix('#'))
                .filter(|hex| hex.len() == 6)
                .ok_or_else(|| invalid("marker category color must be #RRGGBB"))?;
            let rgb = Color::<u8>::from_rgb_u32(u32::from_str_radix(hex, 16)?);
            colors.insert(
                index,
                shrimply_media_import::interchange::math::comment_color(rgb),
            );
        }
    }
    Ok(colors)
}

pub(super) fn bin_markers<'a>(
    index: &HashMap<&'a str, Element<'a>>,
    main_bin: Element<'a>,
) -> HashMap<&'a str, &'a str> {
    // Timeline producers (including timewarp and audio clones) share a bin ID.
    xml::children(main_bin, "entry")
        .filter_map(|entry| {
            entry
                .attribute("producer")
                .and_then(|id| index.get(id).copied())
        })
        .filter_map(|producer| {
            Some((
                producer.property("kdenlive:id")?,
                producer.property("kdenlive:markers")?,
            ))
        })
        .collect()
}

impl<'a> Converter<'a> {
    pub(super) fn producer_clip_markers(
        &self,
        producer: Element<'a>,
    ) -> Result<Vec<ClipMarker>, ImportError> {
        if producer.has_tag_name("tractor") {
            return Ok(Vec::new());
        }
        let data = producer
            .property("kdenlive:id")
            .and_then(|id| self.bin_markers.get(id).copied())
            .or_else(|| producer.property("kdenlive:markers"));
        let items = markers(data, &self.marker_colors, self.fps)?;
        Ok(items
            .into_iter()
            .map(|item| {
                let mut marker = ClipMarker::new(item.start, item.text);
                marker.duration = item.end.saturating_sub(item.start);
                marker.color = item.color;
                marker
            })
            .collect())
    }

    pub(super) fn comment_tracks(
        &mut self,
        active: Element<'a>,
        main_bin: Element<'a>,
    ) -> Result<Vec<CommentTrack>, ImportError> {
        let mut items = self.sequence_comments(active, &mut HashSet::new())?;
        if active
            .property("kdenlive:sequenceproperties.guides")
            .is_none()
        {
            items.extend(markers(
                main_bin.property("kdenlive:docproperties.guides"),
                &self.marker_colors,
                self.fps,
            )?);
        }
        let step = math::time(1, self.fps);
        for item in &mut items {
            item.start = item.start.snapped(step);
            item.end = item.end.snapped(step).max(item.start.saturating_add(step));
        }
        items.sort_by(|left, right| {
            (left.start, left.end, &left.text, left.color.label()).cmp(&(
                right.start,
                right.end,
                &right.text,
                right.color.label(),
            ))
        });
        // A/V instances of the same bin clip expose the same markers twice.
        items.dedup_by(|left, right| {
            left.start == right.start
                && left.end == right.end
                && left.text == right.text
                && left.color == right.color
        });
        let tracks = pack_tracks(
            items
                .into_iter()
                .map(|item| (item.start..item.end, item))
                .collect(),
        )
        .into_iter()
        .map(|items| CommentTrack {
            items: items.into(),
            ..Default::default()
        })
        .collect::<Vec<_>>();
        if !tracks.is_empty() {
            self.warn("Kdenlive sequence guides were imported as comment items. Point guides use one frame; category colors use Shrimply's named palette.");
        }
        Ok(tracks)
    }

    fn sequence_comments(
        &mut self,
        tractor: Element<'a>,
        visiting: &mut HashSet<Uuid>,
    ) -> Result<Vec<CommentItem>, ImportError> {
        let id = parse_uuid(
            tractor
                .property("kdenlive:uuid")
                .ok_or_else(|| invalid("sequence has no UUID"))?,
        )?;
        if !visiting.insert(id) {
            return Err(invalid("cyclic Kdenlive sequence references"));
        }
        let mut result = markers(
            tractor.property("kdenlive:sequenceproperties.guides"),
            &self.marker_colors,
            self.fps,
        )?;
        for lane in self.sequence_lanes(tractor, true) {
            let mut cursor = 0_i64;
            for node in lane
                .children()
                .filter(|node| matches!(node.tag_name().name(), "entry" | "blank"))
            {
                let duration = element_duration(node, self.fps)?;
                let end = cursor
                    .checked_add(duration)
                    .ok_or_else(|| invalid("marker timeline position overflowed"))?;
                if node.has_tag_name("entry") {
                    let producer = self.entry_producer(node)?;
                    let mut comments = Vec::new();
                    if producer.has_tag_name("tractor") {
                        let data = producer
                            .property("kdenlive:id")
                            .and_then(|id| self.bin_markers.get(id).copied())
                            .or_else(|| producer.property("kdenlive:markers"));
                        comments.extend(markers(data, &self.marker_colors, self.fps)?);
                        comments.extend(self.sequence_comments(producer, visiting)?);
                    }
                    if !comments.is_empty() {
                        let source = self.source(producer)?;
                        let offset = entry_in(node, self.fps)?;
                        let source_frame =
                            source.source_frame(offset, "marker source position overflowed")?;
                        let source_start =
                            math::source_time(source_frame, source.speed.abs(), self.fps);
                        if source.speed == FRACTION_ZERO {
                            return Err(invalid("marker clip has zero playback speed"));
                        }
                        for mut item in comments {
                            if let Some((start, finish)) = math::project_marker_range(
                                (item.start, item.end),
                                (math::time(cursor, self.fps), math::time(end, self.fps)),
                                source_start,
                                source.speed,
                                math::time(1, self.fps),
                            ) {
                                item.start = start;
                                item.end = finish;
                                result.push(item);
                            }
                        }
                    }
                }
                cursor = end;
            }
        }
        visiting.remove(&id);
        Ok(result)
    }
}

fn markers(
    data: Option<&str>,
    colors: &HashMap<i64, CommentColor>,
    fps: Fraction,
) -> Result<Vec<CommentItem>, ImportError> {
    let Some(data) = data.filter(|data| !data.trim().is_empty()) else {
        return Ok(Vec::new());
    };
    serde_json::from_str::<Vec<Value>>(data)?
        .into_iter()
        .map(|marker| {
            let pos = marker
                .get("pos")
                .and_then(Value::as_i64)
                .filter(|pos| *pos >= 0)
                .ok_or_else(|| invalid("marker position must be a nonnegative frame number"))?;
            let duration = marker
                .get("duration")
                .map_or(Some(0), Value::as_i64)
                .filter(|duration| *duration >= 0)
                .ok_or_else(|| invalid("marker duration must be a nonnegative frame count"))?;
            let end = pos
                .checked_add(duration)
                .ok_or_else(|| invalid("marker range overflowed"))?;
            let kind = marker
                .get("type")
                .map_or(Some(0), Value::as_i64)
                .ok_or_else(|| invalid("marker category must be an integer"))?;
            let text = marker
                .get("comment")
                .map_or(Some("Marker"), Value::as_str)
                .ok_or_else(|| invalid("marker comment must be text"))?;
            let mut item =
                CommentItem::new(math::time(pos, fps), math::time(end, fps), text.to_owned());
            item.color = colors
                .get(&kind)
                .copied()
                .unwrap_or(LEGACY_COLORS[kind.rem_euclid(LEGACY_COLORS.len() as i64) as usize]);
            Ok(item)
        })
        .collect()
}
