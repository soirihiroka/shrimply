use crate::{Player, WINDOW_SIZE};
use ebi_render::Frame;
use gtk::{gdk, gio, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::Instant,
};

pub fn run(title: &str, player: Player) -> Result<(), String> {
    gtk::init().map_err(|e| e.to_string())?;
    let app = gtk::Application::new(
        Some("dev.shrimply.EbiPresenter"),
        gio::ApplicationFlags::NON_UNIQUE,
    );
    let stage = Rc::new((RefCell::new(player), Cell::new(false)));
    let title = title.to_owned();
    app.connect_activate({
        let stage = stage.clone();
        move |app| {
            if let Some(window) = app.active_window() {
                window.present();
                return;
            }
            let picture = gtk::Picture::new();
            picture.set_can_shrink(true);
            picture.set_content_fit(gtk::ContentFit::Contain);
            picture.add_css_class("ebi-presentation");
            let css = gtk::CssProvider::new();
            css.load_from_string(".ebi-presentation { background-color: black; }");
            gtk::style_context_add_provider_for_display(
                &WidgetExt::display(&picture),
                &css,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
            let window = gtk::ApplicationWindow::builder()
                .application(app)
                .title(&title)
                .default_width(WINDOW_SIZE.0)
                .default_height(WINDOW_SIZE.1)
                .child(&picture)
                .build();
            let keys = gtk::EventControllerKey::new();
            keys.connect_key_released({
                let (stage, picture) = (stage.clone(), picture.clone());
                move |controller, key, _, mods| {
                    if mods.intersects(
                        gdk::ModifierType::CONTROL_MASK
                            | gdk::ModifierType::ALT_MASK
                            | gdk::ModifierType::SUPER_MASK,
                    ) {
                        return;
                    }
                    let now = Instant::now();
                    match key {
                        gdk::Key::Right | gdk::Key::Page_Down | gdk::Key::space => {
                            stage.0.borrow_mut().next(now)
                        }
                        gdk::Key::Left | gdk::Key::Page_Up => stage.0.borrow_mut().previous(),
                        gdk::Key::F11 | gdk::Key::Escape => {
                            let w = controller
                                .widget()
                                .and_downcast::<gtk::ApplicationWindow>()
                                .expect("presenter window");
                            if w.is_fullscreen() {
                                w.unfullscreen();
                            } else if key == gdk::Key::F11 {
                                w.fullscreen();
                            }
                            return;
                        }
                        _ => return,
                    }
                    refresh(&stage, &picture, now);
                }
            });
            window.add_controller(keys);
            window.present();
            let now = Instant::now();
            stage.0.borrow_mut().next(now);
            refresh(&stage, &picture, now);
        }
    });
    let exit = app.run_with_args(&["ebi-presenter"]);
    stage.0.borrow_mut().finish()?;
    if exit != glib::ExitCode::SUCCESS {
        return Err(format!("GTK exited with status {}", exit.get()));
    }
    Ok(())
}

struct PixelBytes(Arc<Frame>);
impl AsRef<[u8]> for PixelBytes {
    fn as_ref(&self) -> &[u8] {
        &self.0.rgba
    }
}

fn draw(player: &RefCell<Player>, picture: &gtk::Picture, now: Instant) -> bool {
    player.borrow_mut().step(
        now,
        |frame| {
            let (w, h) = (frame.width, frame.height);
            let texture = gdk::MemoryTexture::new(
                w as i32,
                h as i32,
                gdk::MemoryFormat::R8g8b8a8,
                &glib::Bytes::from_owned(PixelBytes(frame)),
                w as usize * 4,
            );
            picture.set_paintable(Some(&texture));
            Ok(())
        },
        || {
            if let Some(w) = picture.root().and_downcast::<gtk::ApplicationWindow>() {
                w.close();
            }
        },
    )
}

fn refresh(stage: &Rc<(RefCell<Player>, Cell<bool>)>, picture: &gtk::Picture, now: Instant) {
    if draw(&stage.0, picture, now) && !stage.1.replace(true) {
        let stage = stage.clone();
        picture.add_tick_callback(move |picture, _| {
            if draw(&stage.0, picture, Instant::now()) {
                glib::ControlFlow::Continue
            } else {
                stage.1.set(false);
                glib::ControlFlow::Break
            }
        });
    }
}
