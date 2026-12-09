use super::*;
pub use shrimply_timeline_nori::scene::{
    TimelineModifiers, TrackAddMenuRequest, selected_timeline_items, selected_timeline_tracks,
};
pub(super) struct TimelineRuntime {
    pub(super) scene: shrimply_timeline_nori::scene::Scene,
    pub(super) renderer: TimelineRenderer,
    pub(super) animation_tick_active: bool,
    pub(super) video_recording: Option<video_recording::VideoRecording>,
    pub(super) show_properties: Box<ShowProperties>,
    pub(super) active_context_menu: Option<crate::context_menu::PresentedMenu>,
}
impl TimelineRuntime {
    pub(super) fn new(
        project: Rc<RefCell<Project>>,
        player: SharedPlayerState,
        selection: SharedSelectionState,
        preferences: preferences_store::SharedPreferences,
        property_clipboard: shrimply_property_transfer::SharedClipboard,
        playback_performance: playback_performance::SharedCollector,
        show_properties: Box<ShowProperties>,
    ) -> Self {
        use shrimply_timeline_nori::scene::{Options, RulerBackdrop, Scene};

        let mut scene = Scene::new(
            project,
            player,
            selection,
            preferences,
            property_clipboard,
            playback_performance,
        )
        .with_options(Options {
            ruler_backdrop: RulerBackdrop::ScrollShadow,
        });
        scene.set_stabilization_handler(shrimply_visual_core::stabilization::request);
        Self {
            scene,
            renderer: TimelineRenderer::new(),
            animation_tick_active: false,
            video_recording: None,
            show_properties,
            active_context_menu: None,
        }
    }
}
