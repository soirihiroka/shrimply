use ika::gpu::canvas::Canvas;
use nori_ui::{Button, ControlEvent, Dispatch, Tree, signals::Runtime};
use shrimply_components_nori::{
    Rect, Vec2,
    theme::{Style, Theme, activate},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[test]
fn reorder_activate_remove_and_unmount() {
    let runtime = Runtime::new(|| {});
    let (keys, set_keys) = runtime.create_signal(vec![1, 2]);
    let (visible, show) = runtime.create_signal(true);
    let (value, set) = runtime.create_signal(0);
    let created = Rc::new(Cell::new(0));
    let painted = Rc::new(Cell::new(0));
    let cleaned = Rc::new(RefCell::new(vec![]));
    let mut tree: Tree<u32, Theme> = Tree::new(
        &runtime,
        || {},
        |mount| {
            let created = created.clone();
            let painted = painted.clone();
            let cleaned = cleaned.clone();
            mount.when(
                move || visible.get(),
                move |mount| {
                    let created = created.clone();
                    let painted = painted.clone();
                    let cleaned = cleaned.clone();
                    let keys = keys.clone();
                    let set = set.clone();
                    mount.keyed(
                        move || keys.get(),
                        move |mount, key| {
                            let painted = painted.clone();
                            let cleaned = cleaned.clone();
                            let set = set.clone();
                            created.set(created.get() + 1);
                            mount.component(move |scope| {
                                scope.on_cleanup(move || cleaned.borrow_mut().push(key));
                                move |ui, rect, _: &()| {
                                    painted.set(painted.get() + 1);
                                    let set = set.clone();
                                    ui.draw(
                                        Button::new("select", key).on_click(move || set.set(key)),
                                        rect,
                                    );
                                }
                            })
                        },
                        |bounds, slots| {
                            for (i, slot) in slots.iter_mut().enumerate() {
                                *slot = Rect::from_xywh(bounds.left(), i as f32 * 38., 120., 34.);
                            }
                        },
                    )
                },
            )
        },
    );
    let theme = activate(Style::Adwaita, false);
    let draw = |tree: &mut Tree<u32, Theme>| {
        let canvas = Canvas::new([120, 120]);
        tree.render(&canvas, Rect::from_xywh(0., 0., 120., 120.), theme, &());
        assert!(canvas.into_tile().is_valid());
    };
    draw(&mut tree);
    draw(&mut tree);
    assert_eq!(created.get(), 2);
    assert_eq!(painted.get(), 2);
    tree.dispatch(ControlEvent::FocusNext { reverse: false });
    set_keys.set(vec![2, 1, 3]);
    draw(&mut tree);
    assert_eq!(created.get(), 3);
    assert_eq!(tree.controls().focused(), Some(1));
    let point = Vec2::new(20., 15.);
    tree.dispatch(ControlEvent::Press(point));
    assert!(matches!(
        tree.dispatch(ControlEvent::Release(point)),
        Dispatch::Handled
    ));
    draw(&mut tree);
    assert_eq!(value.get(), 2);
    tree.dispatch(ControlEvent::Press(point));
    set_keys.set(vec![1, 3]);
    draw(&mut tree);
    assert_eq!(tree.controls().captured(), None);
    assert_eq!(*cleaned.borrow(), [2]);
    assert!(matches!(
        tree.dispatch(ControlEvent::Release(point)),
        Dispatch::Ignored
    ));
    show.set(false);
    draw(&mut tree);
    assert!(tree.controls().targets().iter().next().is_none());
    assert_eq!(cleaned.borrow().len(), 3);
    show.set(true);
    draw(&mut tree);
    assert_eq!(created.get(), 5);
    drop(tree);
    assert_eq!(cleaned.borrow().len(), 5);
}

#[test]
fn cursor_pauses_after_typing_and_stops_at_the_accessibility_timeout() {
    use std::time::Duration;
    let cursor = nori_ui::text_entry::CursorBlink::default();
    let sample = |ms, after_edit| cursor.sample(Duration::from_millis(ms), after_edit);
    assert_eq!(sample(0, false), (1., Some(Duration::from_millis(300))));
    assert_eq!(sample(450, false).0, 0.5);
    assert_eq!(sample(600, false).0, 0.);
    assert_eq!(sample(1050, false).0, 0.5);
    assert_eq!(sample(600, true).0, 1.);
    assert_eq!(cursor.sample(cursor.timeout, true), (1., None));
}

#[test]
fn loading_mounts_the_real_entry_once_and_restores_focus_after_the_fallback() {
    use nori_ui::{Role, Spinner, TextField, text_entry::TextEntry};
    use std::time::Duration;
    let runtime = Runtime::new(|| {});
    let (loaded, resolve) = runtime.create_signal(false);
    let mut tree: Tree<u32, Theme> = Tree::new(
        &runtime,
        || {},
        |mount| {
            mount.loading(
                move || loaded.get(),
                |mount| {
                    mount.component(|_| {
                        let mut entry = TextEntry::new("日本語".to_owned());
                        move |ui, rect, _: &()| {
                            TextField::new(&mut entry).autofocus().show(
                                ui,
                                rect,
                                1,
                                "Title",
                                Role::TextInput,
                            )
                        }
                    })
                },
                |mount| mount.bind(|_| Spinner(Duration::ZERO)),
            )
        },
    );
    let theme = activate(Style::Adwaita, false);
    let bounds = Rect::from_xywh(0., 0., 120., 36.);
    let draw =
        |tree: &mut Tree<u32, Theme>| tree.render(&Canvas::new([120, 36]), bounds, theme, &());
    assert!(draw(&mut tree));
    assert_eq!(tree.controls().focused(), None);
    resolve.set(true);
    draw(&mut tree);
    assert_eq!(tree.controls().focused(), Some(1));
    assert!(tree.controls().next_redraw().is_some());
    resolve.set(false);
    assert!(draw(&mut tree));
    assert_eq!(tree.controls().focused(), None);
    resolve.set(true);
    draw(&mut tree);
    assert_eq!(tree.controls().focused(), Some(1));
}

#[test]
fn deleting_selected_text_during_a_pointer_grab_drops_stale_byte_offsets() {
    use nori_ui::text_entry::TextEntry;
    let mut entry = TextEntry::new("The long title — 日本語".into());
    entry.select_all();
    entry.press(
        Rect::from_xywh(0., 0., 240., 32.),
        Vec2::new(41., 12.),
        1,
        false,
    );
    entry.delete(true, false);
    entry.release();
    entry.insert("あ");
    assert_eq!(entry.text(), "あ");
}

#[test]
fn color_edits_keep_one_undo_step_per_drag_and_preserve_hue_at_black() {
    use nori_ui::text_entry::TextEntry;
    use shrimply_components_nori::color::{PALETTE, color_label};
    use shrimply_components_nori::{
        Color,
        color_picker::{ColorPicker, ColorSelection},
    };
    for (name, color) in PALETTE {
        assert_eq!(color_label(color, true), name);
    }
    assert_eq!(
        color_label(Color::from_rgba(0, 0, 0, 204), true),
        "#000000CC"
    );
    let mut picker = ColorPicker::new(Color::BLACK, true);
    picker.set_value(ColorSelection::Hue, 180.);
    picker.set_saturation(255.);
    assert_eq!(picker.hex(), "#000000FF");
    let mut entry = TextEntry::new(picker.hex());
    entry.begin_value_edit();
    for value in [42., 128., 255.] {
        picker.set_value(ColorSelection::Plane, value);
        entry.preview_value(&picker.hex());
    }
    assert_eq!(entry.text(), "#00FFFFFF");
    entry.undo(false);
    assert_eq!(entry.text(), "#000000FF");
    entry.undo(true);
    assert_eq!(entry.text(), "#00FFFFFF");
    assert_eq!(
        picker.parse("3584E4CC"),
        Some(Color::from_rgba(53, 132, 228, 204))
    );
    assert!(
        ColorPicker::new(Color::BLACK, false)
            .parse("#3584E4CC")
            .is_none()
    );
}

#[test]
fn clipped_controls_can_receive_tab_focus_without_stealing_pointer_hits() {
    let runtime = Runtime::new(|| {});
    let mut tree: Tree<u32, Theme> = Tree::new(
        &runtime,
        || {},
        |mount| {
            mount.component(|_| {
                |ui, bounds, _: &()| {
                    ui.with_vertical_scroll(bounds, |ui| {
                        ui.draw(Button::new("First", 1), bounds);
                        let card = Rect::from_xywh(0., 36., 80., 88.);
                        ui.with_vertical_scroll(Rect::from_xywh(0., 0., 80., 124.), |ui| {
                            nori_ui::Expander::new(card.width(), 0.).show(
                                ui,
                                card,
                                Button::new("Next", 2),
                                true,
                                |_, _| {},
                                |ui, body| {
                                    nori_ui::RowGroup::new(&ui.theme).show(
                                        ui,
                                        body,
                                        &[3],
                                        |_| body.height(),
                                        |ui, &id, row| {
                                            ui.draw(Button::new("Child", id), row);
                                        },
                                    );
                                    ui.draw(
                                        Button::new("Hidden", 4),
                                        body.translated(Vec2::new(0., body.height())),
                                    );
                                },
                            );
                        });
                    });
                }
            })
        },
    );
    let bounds = Rect::from_xywh(0., 0., 80., 36.);
    tree.render(
        &Canvas::new([80, 36]),
        bounds,
        activate(Style::Adwaita, false),
        &(),
    );
    for action in [1, 2, 3] {
        tree.dispatch(ControlEvent::FocusNext { reverse: false });
        assert_eq!(tree.controls().focused(), Some(action));
    }
    let controls = tree.controls();
    assert_eq!(controls.targets().iter().count(), 3);
    assert_eq!(controls.targets().iter().nth(2).unwrap().reveal_y, 88.);
    assert_eq!(controls.hit(Vec2::new(20., 55.)), None);
    assert_ne!(controls.hit(Vec2::new(10., 36.)), Some(2));
    assert_eq!(controls.hit(Vec2::new(10., 37.)), None);
}

#[test]
fn selected_radios_keep_pointer_focus_without_reactivating() {
    let runtime = Runtime::new(|| {});
    let bounds = Rect::from_xywh(0., 0., 36., 36.);
    for style in Style::ALL {
        let mut tree: Tree<u32, Theme> = Tree::new(
            &runtime,
            || {},
            |mount| {
                mount.bind(|_| {
                    nori_ui::CheckButton::new("Server", 1)
                        .radio(true)
                        .checked(true)
                })
            },
        );
        tree.render(&Canvas::new([36, 36]), bounds, activate(style, false), &());
        tree.dispatch(ControlEvent::Press(bounds.center()));
        assert!(matches!(
            tree.dispatch(ControlEvent::Release(bounds.center())),
            Dispatch::Handled
        ));
        assert_eq!(tree.controls().focused(), Some(1));
        assert!(matches!(
            tree.dispatch(ControlEvent::Activate(1)),
            Dispatch::Handled
        ));
    }
}

#[test]
fn liquid_glass_menu_opens_at_full_size_and_only_fades_out() {
    use nori_ui::Theme as _;
    use std::time::Duration;
    let menu = activate(Style::LiquidGlass, true).dropdown_style();
    assert_eq!(menu.motion.sample(0., 1., Duration::ZERO), (1., false));
    assert_eq!(menu.opening_scale, 1.);
    let (opacity, fading) = menu.exit.sample(1., 0., menu.exit.duration / 2);
    assert!(fading && opacity > 0. && opacity < 1.);
    assert_eq!(menu.exit.sample(1., 0., menu.exit.duration), (0., false));
}

#[test]
fn nested_views_replay_input_and_propagate_signal_invalidation() {
    let runtime = Runtime::new(|| {});
    let (visible, show) = runtime.create_signal(true);
    let (value, set) = runtime.create_signal(false);
    let bounds = Rect::from_xywh(0., 0., 120., 40.);
    let mut tree: Tree<u32, Theme> = Tree::new(
        &runtime,
        || {},
        |mount| {
            let mut child = mount.when(
                move || visible.get(),
                move |mount| {
                    let value = value.clone();
                    mount.component(move |_| {
                        move |ui, rect, _: &()| {
                            ui.window_handle(rect);
                            let control = Rect::from_xywh(80., 0., 40., 40.);
                            let state = ui.control_state(1, control, value.get(), false);
                            ui.with_activation_area(1, rect, |ui| {
                                ui.register_control(
                                    1,
                                    "switch",
                                    control,
                                    state,
                                    nori_ui::Role::Switch,
                                );
                            });
                        }
                    })
                },
            );
            mount.component(move |_| move |ui, rect, _: &()| ui.draw(&mut child, rect))
        },
    );
    let theme = activate(Style::Adwaita, false);
    let draw = |tree: &mut Tree<u32, Theme>| {
        tree.render(&Canvas::new([120, 40]), bounds, theme, &());
        let stats = tree.controls().layer_stats();
        (stats.recorded, stats.reused)
    };
    assert_eq!(draw(&mut tree), (2, 0));
    assert_eq!(draw(&mut tree), (0, 1));
    assert!(tree.controls().window_handle_at(Vec2::splat(10.)));
    tree.motion(Some(Vec2::splat(10.)));
    assert_eq!(draw(&mut tree), (2, 0));
    tree.motion(Some(Vec2::new(90., 10.)));
    assert_eq!(draw(&mut tree), (2, 0));
    tree.motion(Some(Vec2::new(100., 10.)));
    assert_eq!(draw(&mut tree), (0, 1));
    set.set(true);
    assert_eq!(draw(&mut tree), (2, 0));
    assert!(tree.controls().targets().iter().next().unwrap().selected);
    show.set(false);
    assert_eq!(draw(&mut tree), (1, 0));
    assert_eq!(draw(&mut tree), (0, 1));
    assert!(tree.controls().targets().iter().next().is_none());
    assert!(!tree.controls().window_handle_at(Vec2::splat(10.)));
}

#[test]
fn keyboard_activation_and_typography_changes_invalidate_cached_buttons() {
    #[derive(Clone, Copy, PartialEq)]
    struct FontTheme(Style);

    impl nori_ui::Theme for FontTheme {
        fn palette(&self) -> nori_ui::Palette {
            nori_ui::Theme::palette(&activate(Style::Adwaita, false))
        }
        fn typography(&self) -> std::sync::Arc<nori_theme::Typography> {
            self.0.typography()
        }
    }

    let runtime = Runtime::new(|| {});
    let layouts = Rc::new(Cell::new(0));
    let mut tree: Tree<u32, FontTheme> = Tree::new(
        &runtime,
        || {},
        |mount| {
            let layouts = layouts.clone();
            let button = mount.bind(|_| Button::new("Test", 1));
            mount.group(vec![button], move |bounds, slots| {
                layouts.set(layouts.get() + 1);
                slots.fill(bounds);
            })
        },
    );
    let render = |tree: &mut Tree<u32, FontTheme>, style| {
        tree.render(
            &Canvas::new([120, 40]),
            Rect::from_xywh(0., 0., 120., 40.),
            FontTheme(style),
            &(),
        );
        tree.controls().layer_stats().recorded
    };
    assert_eq!(render(&mut tree, Style::Adwaita), 1);
    assert_eq!(render(&mut tree, Style::Adwaita), 0);
    assert_eq!(render(&mut tree, Style::LiquidGlass), 1);
    assert_eq!(render(&mut tree, Style::LiquidGlass), 0);
    assert!(matches!(
        tree.dispatch(ControlEvent::Activate(1)),
        Dispatch::Activate(1)
    ));
    assert_eq!(render(&mut tree, Style::LiquidGlass), 1);
    assert_eq!(layouts.get(), 2);
}

#[test]
fn retained_disclosure_and_inline_values_preserve_accessible_state() {
    use nori_ui::{EditableLabel, Role};
    let runtime = Runtime::new(|| {});
    let bounds = Rect::from_xywh(0., 0., 256., 88.);
    let mut tree: Tree<u32, Theme, bool> = Tree::new(
        &runtime,
        || {},
        |mount| {
            mount.component(|_| {
                |ui, bounds, &open: &bool| {
                    nori_ui::Expander::new(bounds.width(), 34.).show(
                        ui,
                        bounds,
                        Button::new("Transform", 1),
                        open,
                        |ui, area| ui.draw(Button::new("Reset", 3), area),
                        |ui, area| {
                            ui.draw(
                                EditableLabel::new("960", 2)
                                    .input_label("Position X")
                                    .numeric("X", "px"),
                                area,
                            )
                        },
                    );
                }
            })
        },
    );
    for style in Style::ALL {
        for open in [false, true, true, false] {
            tree.render(
                &Canvas::new([256, 88]),
                bounds,
                activate(style, false),
                &open,
            );
            let mut targets = tree.controls().targets().iter();
            let header = targets.next().unwrap().accessible_node();
            assert_eq!(header.role(), Role::DisclosureTriangle);
            assert_eq!(header.is_expanded(), Some(open));
            assert_eq!(header.label(), Some("Transform"));
            let reset = targets.next().unwrap().accessible_node();
            assert_eq!(reset.label(), Some("Reset"));
            if open {
                let field = targets.next().unwrap().accessible_node();
                assert_eq!(field.role(), Role::TextInput);
                assert_eq!(field.label(), Some("Position X"));
                assert_eq!(field.value(), Some("960"));
            }
            assert!(targets.next().is_none());
        }
    }
}

#[test]
fn toggle_group_tabs_once_and_skips_disabled_options_with_arrows() {
    use nori_ui::{Icon, ToggleGroup};
    let runtime = Runtime::new(|| {});
    let mut tree: Tree<u32, Theme, usize> =
        Tree::new(
            &runtime,
            || {},
            |mount| {
                mount.component(|_| {
                    |ui, _, selected: &usize| {
                        let buttons = ["Left", "Middle", "Right"].into_iter().enumerate().map(
                            |(i, label)| {
                                (
                                    Button::new(label, i as u32).disabled(i == 1),
                                    Icon::new("object-select-symbolic"),
                                )
                            },
                        );
                        ui.draw(
                            ToggleGroup::new(buttons, *selected),
                            Rect::from_xywh(0., 0., 144., 34.),
                        );
                        ui.draw(Button::new("Done", 3), Rect::from_xywh(0., 36., 144., 34.));
                    }
                })
            },
        );
    let render = |tree: &mut Tree<u32, Theme, usize>, index| {
        tree.render(
            &Canvas::new([144, 72]),
            Rect::from_xywh(0., 0., 144., 72.),
            activate(Style::Adwaita, false),
            &index,
        );
    };
    // The selected option is disabled. The first enabled option must remain reachable.
    render(&mut tree, 1);
    tree.dispatch(ControlEvent::FocusNext { reverse: false });
    assert_eq!(tree.controls().focused(), Some(0));
    assert!(matches!(
        tree.dispatch(ControlEvent::GroupNext { reverse: false }),
        Dispatch::Activate(2)
    ));
    render(&mut tree, 2);
    tree.dispatch(ControlEvent::FocusNext { reverse: false });
    assert_eq!(tree.controls().focused(), Some(3));
    assert!(matches!(
        tree.dispatch(ControlEvent::GroupNext { reverse: true }),
        Dispatch::Ignored
    ));
    tree.dispatch(ControlEvent::FocusNext { reverse: true });
    assert_eq!(tree.controls().focused(), Some(2));
    assert!(matches!(
        tree.dispatch(ControlEvent::GroupNext { reverse: true }),
        Dispatch::Activate(0)
    ));
}

#[test]
fn selectable_paragraph_hits_wrapped_lines_and_rejects_edits() {
    use nori_ui::{
        Role, TextField,
        text_entry::{Movement, TextEntry},
    };
    let original = "alpha beta gamma delta epsilon zeta eta theta iota";
    let value = Rc::new(RefCell::new(TextEntry::new(original.into()).read_only()));
    let runtime = Runtime::new(|| {});
    let mut tree: Tree<u32, Theme> = Tree::new(
        &runtime,
        || {},
        |mount| {
            let value = value.clone();
            mount.component(move |_| {
                move |ui, rect, _: &()| {
                    TextField::new(&mut value.borrow_mut()).autofocus().show(
                        ui,
                        rect,
                        1,
                        "Details",
                        Role::TextInput,
                    );
                }
            })
        },
    );
    let bounds = Rect::from_xywh(0., 0., 112., 100.);
    tree.render(
        &Canvas::new([112, 100]),
        bounds,
        activate(Style::Adwaita, false),
        &(),
    );
    assert_eq!(tree.controls().focused(), Some(1));
    assert!(tree.controls().next_redraw().is_none());
    let mut entry = value.borrow_mut();
    entry.press(bounds, Vec2::new(6., bounds.center().y), 2, false);
    entry.release();
    assert!(entry.selection().start > 0);
    assert!(!entry.selected_text().is_empty());
    entry.select_all();
    entry.set_preedit("あ", None);
    entry.insert("a");
    entry.delete(false, false);
    entry.preview_value("b");
    assert_eq!(entry.text(), original);
    assert!(!entry.composing());
    entry.move_cursor(Movement::Character(-1), false);
    assert_eq!(entry.selection(), 0..0);
    entry.move_cursor(Movement::Line(1), true);
    assert!(!entry.selection().is_empty());
    assert!(entry.selection().end < original.len());
}

#[test]
fn filtering_to_an_empty_menu_preserves_the_search_entry_and_its_modal_scope() {
    use nori_ui::{Dropdown, DropdownOption, DropdownState, Role};
    let runtime = Runtime::new(|| {});
    let mut tree: Tree<usize, Theme, usize> = Tree::new(
        &runtime,
        || {},
        |mount| {
            mount.component(|_| {
                let mut state = DropdownState::default();
                move |ui, bounds, &count: &usize| {
                    ui.draw(Button::new("Behind", 3), bounds);
                    let item = |_| DropdownOption {
                        action: 2,
                        label: "Gain",
                        disabled: false,
                        selected: false,
                        trailing_icon: None,
                    };
                    Dropdown::indexed(count, None, Rect::from_xywh(50., 12., 120., 34.), &item)
                        .searchable("Search modifiers", 0, 1)
                        .show(ui, bounds, &mut state);
                    assert!(state.highlighted.is_none());
                }
            })
        },
    );
    for style in Style::ALL {
        for count in [1, 0, 0, 1] {
            tree.render(
                &Canvas::new([320, 240]),
                Rect::from_xywh(0., 0., 320., 240.),
                activate(style, false),
                &count,
            );
            let mut targets = tree.controls().targets().iter();
            let field = targets.next().unwrap().accessible_node();
            assert_eq!(field.role(), Role::SearchInput);
            assert_eq!(field.label(), Some("Search modifiers"));
            assert_eq!(targets.count(), count);
        }
    }
}

#[test]
fn filtering_keeps_source_indices_across_scroll_and_selection() {
    let items = (0..10_000).collect::<Vec<_>>();
    let mut rows = nori::virtual_list::RowFilter::default();
    let visits = Cell::new(0);
    rows.filter(&items, |item| {
        visits.set(visits.get() + 1);
        item % 2 == 1
    });
    for start in [0, 4200, 37, 4999] {
        let mut indices = rows.indices(items.len());
        assert_eq!(indices.len(), 5000);
        assert_eq!(indices.nth(start), Some(start * 2 + 1));
        assert_eq!(rows.position(start * 2), None);
        assert_eq!(rows.position(start * 2 + 1), Some(start));
    }
    assert_eq!(visits.get(), items.len());
    rows.filter(&items, |_| false);
    assert_eq!(rows.indices(items.len()).len(), 0);
    rows.reset();
    assert!(rows.indices(items.len()).eq(0..items.len()));
}

#[test]
fn sheet_drag_preserves_scroll_ownership_and_cancellation() {
    let mut swipe = nori_ui::DropdownState::default().swipe;
    let pull = Vec2::new(0., 120.);
    swipe.begin(false);
    assert!(!swipe.drag(pull, 180.));
    assert_eq!(swipe.end(false, 600.), None);
    swipe.begin(true);
    assert!(!swipe.drag(-pull, 180.));
    assert!(!swipe.drag(pull, 180.));
    assert_eq!(swipe.end(false, 600.), None);
    swipe.begin(true);
    assert!(swipe.drag(pull, 180.));
    assert_eq!(swipe.end(true, 600.), Some(false));
    swipe.begin(true);
    assert!(swipe.drag(Vec2::new(11., 13.), 180.));
    assert_eq!(swipe.end(false, 350.), Some(true));
    swipe.begin(true);
    assert!(swipe.drag(pull, 180.));
    assert_eq!(swipe.end(false, 0.), Some(true));
}

#[test]
fn touch_dropdown_keeps_the_selection_visible_in_a_modal_sheet() {
    use nori_ui::{Dropdown, DropdownOption, DropdownState};
    let runtime = Runtime::new(|| {});
    let mut tree: Tree<usize, Theme> = Tree::new(
        &runtime,
        || {},
        |mount| {
            mount.component(|_| {
                let mut state = DropdownState::default();
                state.bottom_sheet = true;
                move |ui, bounds: Rect, _| {
                    ui.draw(Button::new("Behind", 1000), bounds);
                    let option = |index| DropdownOption {
                        action: index,
                        label: "Language",
                        selected: index == 999,
                        disabled: false,
                        trailing_icon: None,
                    };
                    Dropdown::indexed(1000, Some(999), bounds, &option)
                        .show_on::<_, ()>(ui, bounds, &mut state, |_, _, _, _| {
                            panic!("touch sheets must not request a native popup")
                        })
                        .unwrap();
                    let sheet = state.bounds.unwrap();
                    assert_eq!(sheet.bottom(), bounds.bottom());
                    assert_eq!(sheet.center().x, bounds.center().x);
                    assert!(sheet.width() <= bounds.width());
                    assert!(sheet.height() <= bounds.height());
                }
            })
        },
    );
    for style in Style::ALL {
        for size in [[320, 180], [960, 720]] {
            let bounds = Rect::from_xywh(0., 0., size[0] as f32, size[1] as f32);
            tree.render(&Canvas::new(size), bounds, activate(style, false), &());
            let rows = tree.controls().targets();
            assert!(rows.iter().count() < 20);
            assert!(!rows.iter().any(|row| row.action == 1000));
            assert!(rows.iter().any(|row| row.action == 999 && row.selected));
        }
    }
}

#[test]
fn indexed_dropdown_only_requests_rows_near_the_selected_page() {
    use nori_ui::{Dropdown, DropdownOption, DropdownState};
    const COUNT: usize = 10_000;
    let runtime = Runtime::new(|| {});
    let mut tree: Tree<usize, Theme, bool> = Tree::new(
        &runtime,
        || {},
        |mount| {
            let mut menu = mount.component(|_| {
                let mut state = DropdownState::default();
                move |ui, bounds, _: &()| {
                    let item = |index| {
                        assert!((COUNT - 20..COUNT).contains(&index));
                        DropdownOption {
                            action: index,
                            label: "Choose language",
                            selected: index == COUNT - 1,
                            disabled: false,
                            trailing_icon: None,
                        }
                    };
                    Dropdown::indexed(
                        COUNT,
                        Some(COUNT - 1),
                        Rect::from_xywh(80., 112., 120., 32.),
                        &item,
                    )
                    .stable_labels()
                    .show(ui, bounds, &mut state);
                }
            });
            mount.component(move |_| {
                move |ui, bounds, _: &bool| {
                    ui.window_handle(bounds);
                    ui.draw(Button::new("Behind", COUNT), bounds);
                    ui.draw(&mut menu, bounds);
                }
            })
        },
    );
    // First settle the modal depth, then invalidate just the parent, then reuse both.
    for (step, prop) in [false, false, true, true].into_iter().enumerate() {
        tree.render(
            &Canvas::new([320, 180]),
            Rect::from_xywh(0., 0., 320., 180.),
            activate(Style::LiquidGlass, false),
            &prop,
        );
        assert!(!tree.controls().window_handle_at(Vec2::splat(5.)));
        let targets = tree.controls().targets();
        assert!(!targets.iter().any(|t| t.action == COUNT));
        assert!(targets.iter().any(|t| t.action == COUNT - 1 && t.selected));
        if step >= 2 {
            let stats = tree.controls().layer_stats();
            assert_eq!(stats.reused, 1);
            assert_eq!(stats.recorded, usize::from(step == 2));
        }
    }
    // The popup stays mounted. A change to the host's text metrics must
    // reveal the selected item and release the previous widest measurement.
    let widths = [1., 2., 1.].map(|scale| {
        nori_ui::canvas::TextOptions::new(scale).scope(|| {
            tree.render(
                &Canvas::new([320, 180]),
                Rect::from_xywh(0., 0., 320., 180.),
                activate(Style::LiquidGlass, false),
                &true,
            );
            tree.controls()
                .targets()
                .iter()
                .find(|t| t.action == COUNT - 1 && t.selected)
                .unwrap()
                .bounds
                .width()
        })
    });
    assert!(widths[1] > widths[0]);
    assert_eq!(widths[0], widths[2]);
}

#[test]
fn leaving_children_finish_painting_without_focus_or_pointer_targets() {
    use nori_ui::layout::RevealedList;
    use std::time::Duration;
    let runtime = Runtime::new(|| {});
    let painted = Rc::new(Cell::new(0));
    let mut tree: Tree<u32, Theme, bool> = Tree::new(
        &runtime,
        || {},
        |mount| {
            let painted = painted.clone();
            mount.component(move |_| {
                let mut children = RevealedList::default();
                children.active.insert(1, "Expression");
                move |ui, bounds, &open: &bool| {
                    if !open && children.active.contains_key(&1) {
                        children.transition(1);
                        let child = children.active.remove(&1).unwrap();
                        children.retire(1, child);
                    }
                    children.advance(&mut ui.controls.animating, Duration::from_millis(180));
                    let height = children.height(1, |_| 34.);
                    let rest = children.show(
                        1,
                        ui,
                        bounds,
                        |_| 34.,
                        |ui, rect, label| {
                            painted.set(painted.get() + 1);
                            ui.draw(Button::new(label, 1), rect);
                        },
                    );
                    assert_eq!(rest.top() - bounds.top(), height);
                }
            })
        },
    );
    let bounds = Rect::from_xywh(0., 0., 120., 40.);
    let theme = activate(Style::Adwaita, false);
    tree.render(&Canvas::new([120, 40]), bounds, theme, &true);
    let point = Vec2::splat(10.);
    assert_eq!(tree.controls().hit(point), Some(1));
    tree.dispatch(ControlEvent::Press(point));
    tree.render(&Canvas::new([120, 40]), bounds, theme, &false);
    assert_eq!(painted.get(), 2);
    assert_eq!(tree.controls().hit(point), None);
    assert_eq!(tree.controls().focused(), None);
    assert_eq!(tree.controls().captured(), None);
}

#[test]
fn editable_paragraph_keeps_the_visual_column_and_scroll_origin() {
    use nori_ui::{
        Role, TextField,
        text_entry::{Movement, TextEntry},
    };
    let mut entry = TextEntry::new(String::new()).multiline();
    entry.insert("abcdef\r\nx\rabcdef\n東京\nlast");
    assert_eq!(entry.text(), "abcdef\nx\nabcdef\n東京\nlast");
    let entry = Rc::new(RefCell::new(entry));
    let runtime = Runtime::new(|| {});
    let mut tree: Tree<u32, Theme> = Tree::new(
        &runtime,
        || {},
        |mount| {
            let entry = entry.clone();
            mount.component(move |_| {
                move |ui, rect, _: &()| {
                    TextField::new(&mut entry.borrow_mut()).autofocus().show(
                        ui,
                        rect,
                        1,
                        "Text",
                        Role::TextInput,
                    );
                }
            })
        },
    );
    let bounds = Rect::from_xywh(0., 0., 180., 62.);
    let draw = |tree: &mut Tree<u32, Theme>| {
        tree.render(
            &Canvas::new([180, 62]),
            bounds,
            activate(Style::Adwaita, false),
            &(),
        );
    };
    draw(&mut tree);
    assert_eq!(
        tree.controls().targets().iter().next().unwrap().role,
        Role::MultilineTextInput
    );
    {
        let mut field = entry.borrow_mut();
        assert!(field.can_scroll());
        let content = field.geometry().unwrap().content;
        assert!(content.contains(field.caret_bounds().unwrap().center()));
        assert!(!field.scroll_by(1000.));
        assert!(field.scroll_by(-1000.));
    }
    draw(&mut tree);
    let mut field = entry.borrow_mut();
    assert!(field.caret_bounds().is_none());
    let content = field.geometry().unwrap().content;
    let thumb = Vec2::new(bounds.right() - 5., content.top() + 5.);
    assert!(field.scrollbar_hit(thumb));
    assert!(!field.scrollbar_hit(content.center()));
    field.set_preedit("東京", Some((6, 6)));
    let selection = field.selection();
    field.press(content, thumb, 1, false);
    field.drag(content, thumb + Vec2::new(-40., 100.));
    field.release();
    assert!(!field.dragging());
    assert_eq!(selection, field.selection());
    assert!(field.composing());
    field.set_preedit("", None);
    assert!(!field.scroll_by(1000.));
    assert!(field.scroll_by(-1000.));
    field.press(content, content.min + Vec2::splat(5.), 3, false);
    field.release();
    assert_eq!(field.selected_text().trim_end(), "abcdef");
    field.select_chars(4, 4);
    field.move_cursor(Movement::Line(1), false);
    field.move_cursor(Movement::Line(1), false);
    assert_eq!(field.selection(), 13..13);
    field.move_cursor(Movement::LineEnd(-1), false);
    field.move_cursor(Movement::LineEnd(1), true);
    assert_eq!(field.selected_text(), "abcdef");
    let before = field.revision();
    field.set_preedit("", None);
    assert_eq!(field.revision(), before);
    field.set_preedit("日本", Some((6, 6)));
    assert_ne!(field.revision(), before);
    assert!(field.composing());
    field.insert("日本語");
    assert_eq!(field.text(), "abcdef\nx\n日本語\n東京\nlast");
    field.undo(false);
    assert_eq!(field.selected_text(), "abcdef");
}

#[test]
fn logical_deletion_crosses_lines_and_scripts_without_splitting_clusters() {
    use nori_ui::text_entry::TextEntry;
    let mut field = TextEntry::new("日本語\ne\u{301} אבג".into()).multiline();
    field.delete(true, true);
    assert_eq!(field.text(), "日本語\ne\u{301} ");
    field.delete(true, false);
    field.delete(true, false);
    assert_eq!(field.text(), "日本語\n");
    field.delete(true, false);
    assert_eq!(field.text(), "日本語");
    field.select_chars(0, 0);
    field.delete(false, true);
    assert_eq!(field.text(), "");
    field.undo(false);
    field.delete(false, false);
    assert_eq!(field.text(), "本語");
    let mut field = TextEntry::new("Xa\u{301}Y".into());
    field.select_chars(2, 2);
    assert_eq!(field.selection_chars(), [3, 3]);
    field.delete(true, false);
    assert_eq!(field.text(), "XY");
    field.undo(false);
    field.select_chars(2, 1);
    assert_eq!(field.selection_chars(), [3, 1]);
    field.insert("あ");
    assert_eq!(field.text(), "XあY");
}

#[test]
fn progress_and_tooltips_survive_retained_replay() {
    use nori_ui::Progress;

    let runtime = Runtime::new(|| {});
    let mut tree: Tree<u32, Theme, bool> = Tree::new(
        &runtime,
        || {},
        |mount| {
            mount.component(|_| {
                |ui, rect, busy: &bool| {
                    let progress = if *busy {
                        Progress::Indeterminate
                    } else {
                        Progress::Fraction(0.25)
                    };
                    ui.draw(
                        Button::new("Bake", 1)
                            .disabled(true)
                            .tooltip("Rendering frames")
                            .progress(progress),
                        rect,
                    );
                }
            })
        },
    );
    let theme = activate(Style::Adwaita, false);
    let rect = Rect::from_xywh(0., 0., 120., 36.);
    let render = |tree: &mut Tree<u32, Theme, bool>, busy| {
        tree.render(&Canvas::new([120, 36]), rect, theme, &busy)
    };
    render(&mut tree, false);
    tree.motion(Some(rect.center()));
    render(&mut tree, false);
    let deadline = tree.controls().next_redraw().expect("tooltip timer");
    let node = tree
        .controls()
        .targets()
        .iter()
        .next()
        .unwrap()
        .accessible_node();
    assert!(node.is_busy() && node.is_disabled());
    assert_eq!(node.numeric_value(), Some(0.25));
    assert_eq!(node.description(), Some("Rendering frames"));
    assert_eq!(tree.controls().hit(rect.center()), None);
    assert!(!render(&mut tree, false));
    assert_eq!(tree.controls().next_redraw(), Some(deadline));
    tree.motion(None);
    render(&mut tree, false);
    assert_eq!(tree.controls().next_redraw(), None);
    assert!(render(&mut tree, true));
    assert!(render(&mut tree, true));
    assert_eq!(
        tree.controls()
            .targets()
            .iter()
            .next()
            .unwrap()
            .accessible_node()
            .numeric_value(),
        None
    );
}

fn scale_tree() -> Tree<u8, Theme, f32> {
    use nori_ui::scale::Scale;

    let runtime = Runtime::new(|| {});
    Tree::new(
        &runtime,
        || {},
        |mount| mount.bind(|fraction: &f32| Scale::new("Playback", 1, *fraction)),
    )
}

#[test]
fn adwaita_scale_retains_thumb_geometry_and_fractional_scroll() {
    use nori_ui::scale::ScrollGesture;
    let mut tree = scale_tree();
    let bounds = Rect::from_xywh(0., 0., 320., 48.);
    let theme = activate(Style::Adwaita, false);
    let center = bounds.center();
    let mut gesture = ScrollGesture::new(center);
    for tick in 1..=4 {
        tree.render(&Canvas::new([320, 48]), bounds, theme, &0.5);
        let controls = tree.controls();
        let (_, amount) = controls
            .slider_scroll(center, Vec2::new(-1., 0.), false, Some(&mut gesture))
            .unwrap();
        // 296 logical pixels of trough. Rounding individual events would lose all four.
        assert_eq!(
            amount.value(45., 0.0..=90., 1.).round(),
            if tick < 2 { 45. } else { 46. }
        );
    }
    let scale = tree
        .controls()
        .targets()
        .iter()
        .find(|t| t.action == 1)
        .unwrap()
        .slider
        .unwrap();
    assert_eq!(scale.thumb.size(), Vec2::splat(20.));
    let grab = center + Vec2::new(9., 0.);
    let mut drag = scale.begin(grab, false, 0.1);
    assert_eq!(drag.update(grab, true), 0.5);
    assert!(drag.fine());
    assert_eq!(drag.update(grab + Vec2::new(146., 0.), true), 0.625);
}

#[test]
fn glass_scale_tracks_the_pointer_through_both_thumb_stops() {
    let mut tree = scale_tree();
    let bounds = Rect::from_xywh(0., 0., 320., 48.);
    let theme = activate(Style::LiquidGlass, false);
    let render = |tree: &mut Tree<u8, Theme, f32>, fraction| {
        tree.render(&Canvas::new([320, 48]), bounds, theme, &fraction);
        tree.controls()
            .targets()
            .iter()
            .next()
            .unwrap()
            .slider
            .unwrap()
    };
    let start = render(&mut tree, 0.);
    let end = render(&mut tree, 1.);
    for stop in [start, end] {
        let mut grab = stop.begin(stop.thumb.center(), false, 0.1);
        assert_eq!(grab.update(stop.thumb.center(), false), stop.fraction);
        let outward = Vec2::new(if stop.fraction == 0. { -1. } else { 1. }, 0.);
        assert_eq!(
            grab.update(stop.thumb.center() + outward, false),
            stop.fraction
        );
        assert_eq!(grab.update(bounds.center(), false), 0.5);
    }
    let near_stop = render(&mut tree, 0.01);
    let mut grab = near_stop.begin(near_stop.thumb.center(), false, 0.1);
    // SwiftUI moves on the first point back from a stop, even when the
    // lifted lens extends past the rail.
    let expected = near_stop.fraction + 1. / near_stop.travel;
    assert_eq!(
        grab.update(near_stop.thumb.center() + Vec2::X, false),
        expected
    );
    assert_eq!(grab.update(Vec2::new(3., 24.), false), 0.);
    let mut page = start.begin(bounds.center(), true, 0.1);
    assert_eq!(page.update(bounds.center(), true), 0.1);
    assert_eq!(page.live_fraction, Some(0.1));
    // At minimum, the leftmost pixel is part of the thumb. A grab
    // there preserves the pointer offset, just as it does at maximum.
    for (stop, edge, step) in [(start, 0., 1.), (end, 319., -1.)] {
        let mut drag = stop.begin(Vec2::new(edge, 24.), false, 0.1);
        assert_eq!(
            drag.update(Vec2::new(edge + step, 24.), false),
            stop.fraction + step / stop.travel
        );
    }
    // Start away from the thumb to exercise absolute track seeking.
    let mut drag = render(&mut tree, 0.5).begin(Vec2::new(0., 24.), false, 0.1);
    for x in [0., 3., 7., 11., 160., 309., 313., 317., 320.] {
        let fraction = drag.update(Vec2::new(x, 24.), false);
        assert_eq!(fraction, ((x - start.start) / start.travel).clamp(0., 1.));
        assert_eq!(drag.live_fraction, Some(fraction));
        let scale = render(&mut tree, fraction);
        assert_eq!(
            scale.thumb.center().x,
            x.clamp(start.thumb.center().x, end.thumb.center().x)
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn async_button_survives_repaint_and_releases_pending_work_on_removal() {
    let runtime = Runtime::new(|| {});
    let (visible, show) = runtime.create_signal(true);
    let (value, set) = runtime.create_signal(0);
    let (tx, rx) = async_channel::unbounded();
    let starts = Rc::new(Cell::new(0));
    let mut tree: Tree<u32, Theme> = Tree::new(
        &runtime,
        || {},
        |mount| {
            let starts = starts.clone();
            mount.when(
                move || visible.get(),
                move |mount| {
                    let rx = rx.clone();
                    let set = set.clone();
                    let starts = starts.clone();
                    mount.bind(move |_: &()| {
                        let rx = rx.clone();
                        let set = set.clone();
                        let starts = starts.clone();
                        Button::new("Load", 1).on_click_async(async move || {
                            starts.set(starts.get() + 1);
                            set.set(rx.recv().await.unwrap());
                        })
                    })
                },
            )
        },
    );
    let theme = activate(Style::Adwaita, false);
    let draw = |tree: &mut Tree<u32, Theme>| {
        let canvas = Canvas::new([120, 40]);
        tree.render(&canvas, Rect::from_xywh(0., 0., 120., 40.), theme, &());
        assert!(canvas.into_tile().is_valid());
    };
    draw(&mut tree);
    let p = Vec2::new(12., 12.);
    tree.dispatch(ControlEvent::Press(p));
    assert!(matches!(
        tree.dispatch(ControlEvent::Release(p)),
        Dispatch::Handled
    ));
    tree.dispatch(ControlEvent::Activate(1));
    draw(&mut tree);
    let target = tree.controls().targets().iter().next().unwrap();
    assert!(target.disabled && target.accessible_node().is_busy());
    draw(&mut tree);
    assert_eq!(starts.get(), 1);
    tx.try_send(42).unwrap();
    draw(&mut tree);
    assert_eq!(value.get(), 42);
    assert!(!tree.controls().targets().iter().next().unwrap().disabled);
    assert!(matches!(
        tree.dispatch(ControlEvent::Activate(1)),
        Dispatch::Handled
    ));
    draw(&mut tree);
    assert_eq!(starts.get(), 2);
    show.set(false);
    draw(&mut tree);
    tx.try_send(77).unwrap();
    runtime.flush();
    assert_eq!(value.get(), 42);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn cached_async_button_rebinds_after_being_clipped_out() {
    let runtime = Runtime::new(|| {});
    let (visible, show) = runtime.create_signal(true);
    let (submitted, submit) = runtime.create_signal(false);
    let mut tree: Tree<u32, Theme> = Tree::new(
        &runtime,
        || {},
        |mount| {
            let mut child = mount.bind(move |_: &()| {
                let submit = submit.clone();
                Button::new("Submit", 1).on_click_async(async move || submit.set(true))
            });
            mount.component(move |_| {
                move |ui, rect, _: &()| {
                    if visible.get() {
                        ui.draw(&mut child, rect);
                    }
                }
            })
        },
    );
    let theme = activate(Style::Adwaita, false);
    for visible in [true, false, true] {
        show.set(visible);
        tree.render(
            &Canvas::new([120, 40]),
            Rect::from_xywh(0., 0., 120., 40.),
            theme,
            &(),
        );
    }
    tree.dispatch(ControlEvent::Activate(1));
    runtime.flush();
    assert!(submitted.get());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn scoped_request_invalidates_a_loading_leaf_and_drops_on_unmount() {
    let runtime = Runtime::new(|| {});
    let (visible, show) = runtime.create_signal(true);
    let (send, receive) = async_channel::bounded::<Rc<String>>(1);
    let mut tree: Tree<u32, Theme> = Tree::new(
        &runtime,
        || {},
        |mount| {
            mount.when(
                move || visible.get(),
                move |mount| {
                    let receive = receive.clone();
                    mount.component(move |scope| {
                        let title =
                            scope.resource_async(async move { receive.recv().await.unwrap() });
                        move |ui, rect, _: &()| {
                            if let Some(title) = title.get() {
                                ui.draw(Button::new(&title, 1), rect);
                            } else {
                                ui.draw(nori_ui::Spinner(std::time::Duration::ZERO), rect);
                            }
                        }
                    })
                },
            )
        },
    );
    let theme = activate(Style::Adwaita, false);
    let draw = |tree: &mut Tree<u32, Theme>| {
        tree.render(
            &Canvas::new([120, 36]),
            Rect::from_xywh(0., 0., 120., 36.),
            theme,
            &(),
        )
    };
    assert!(draw(&mut tree));
    assert_eq!(send.receiver_count(), 2);
    send.try_send(Rc::new("Open".into())).unwrap();
    draw(&mut tree);
    assert!(
        tree.controls()
            .targets()
            .iter()
            .any(|target| target.action == 1)
    );
    assert_eq!(send.receiver_count(), 1);
    show.set(false);
    draw(&mut tree);
    show.set(true);
    assert!(draw(&mut tree));
    assert_eq!(send.receiver_count(), 2);
    show.set(false);
    draw(&mut tree);
    assert_eq!(send.receiver_count(), 1);
}

#[test]
fn shape_only_theme_changes_reach_clipped_leaves_and_share_one_props_snapshot() {
    use nori_ui::scale::Scale;
    #[derive(Clone, Copy, PartialEq)]
    struct Thumb(f32);
    impl nori_ui::Theme for Thumb {
        fn palette(&self) -> nori_ui::Palette {
            nori_ui::Theme::palette(&Theme::new(Style::Adwaita, false))
        }

        fn scale_style(&self, hover: f32, _: f32) -> nori_theme::ScaleStyle {
            let mut style = nori_theme::ScaleStyle::from_palette(self.palette(), hover);
            style.size = Vec2::splat(self.0);
            style
        }
    }

    let runtime = Runtime::new(|| {});
    let (visible, show) = runtime.create_signal(true);
    let mut tree: Tree<u8, Thumb, Rc<f32>> = Tree::new(
        &runtime,
        || {},
        |mount| {
            let rows = (0..2)
                .map(|action| {
                    mount.bind(move |value: &Rc<f32>| Scale::new("Position", action, **value))
                })
                .collect();
            mount.group(rows, move |_, slots| {
                slots[0] = Rect::from_xywh(0., 0., 160., 48.);
                if visible.get() {
                    slots[1] = Rect::from_xywh(0., 48., 160., 48.);
                }
            })
        },
    );
    let value = Rc::new(0.5);
    let mut draw = |size| {
        tree.render(
            &Canvas::new([160, 96]),
            Rect::from_xywh(0., 0., 160., 96.),
            Thumb(size),
            &value,
        );
        assert_eq!(Rc::strong_count(&value), 2);
        let controls = tree.controls();
        for target in controls.targets().iter() {
            assert_eq!(target.slider.unwrap().thumb.size(), Vec2::splat(size));
        }
        (
            controls.layer_stats().recorded,
            controls.layer_stats().reused,
        )
    };
    assert_eq!(draw(16.), (2, 0));
    assert_eq!(draw(16.), (0, 2));
    show.set(false);
    assert_eq!(draw(22.), (1, 0));
    show.set(true);
    assert_eq!(draw(22.), (1, 1));
    assert_eq!(draw(22.), (0, 2));
}

#[test]
fn local_theme_scopes_restore_typography_and_corners() {
    use ika::draw::Corners;
    use nori_ui::canvas::TextEnvironment;

    let runtime = Runtime::new(|| {});
    let mut tree: Tree<u8, Theme> = Tree::new(
        &runtime,
        || {},
        |mount| {
            mount.component(|_| {
                |ui, rect, _| {
                    let parent = TextEnvironment::current();
                    ui.with_theme(Theme::new(Style::LiquidGlass, true), |local| {
                        assert!(matches!(
                            local.painter.corners(rect, 6.),
                            Corners::Continuous(_)
                        ));
                        assert!(TextEnvironment::current() != parent);
                        local.draw(Button::new("Child", 1), rect);
                    });
                    assert!(matches!(ui.painter.corners(rect, 6.), Corners::Round(_)));
                    assert!(TextEnvironment::current() == parent);
                }
            })
        },
    );
    tree.render(
        &Canvas::new([160, 48]),
        Rect::from_xywh(0., 0., 160., 48.),
        Theme::new(Style::Adwaita, false),
        &(),
    );
    assert_eq!(tree.controls().targets().iter().next().unwrap().action, 1);
}

#[test]
fn fullscreen_palette_follows_adwaita_osd_and_the_material_seed() {
    use nori_ui::Theme as _;
    use shrimply_components_nori::theme::{ThemeColors, activate_with};
    let light = Theme::new(Style::Adwaita, false);
    let osd = light.on_screen_display();
    assert_eq!(
        osd.scale_style(0., 0.).highlight.to_array(),
        [1., 1., 1., 0.75]
    );
    assert_eq!(osd.colors.window_bg.to_array(), [0., 0., 0., 0.7]);
    assert_eq!(
        osd.scale_style(0., 0.).thumb,
        light.scale_style(0., 0.).thumb
    );

    let seed = panko::Color::from_srgba(light.colors.accent_bg.to_array());
    let options = ThemeColors {
        accent: Some(seed),
        ..ThemeColors::default()
    };
    let dark = activate_with(Style::MaterialExpressive, true, options);
    let parent = activate_with(Style::MaterialExpressive, false, options);
    let local = parent.on_screen_display().scale_style(0., 0.);
    let expected = dark.scale_style(0., 0.);
    assert_eq!(local.track, expected.track);
    assert_eq!(local.highlight, expected.highlight);
    assert_ne!(local.track, parent.scale_style(0., 0.).track);
}

#[test]
fn host_text_scale_reflows_retained_rows_and_restores_the_parent() {
    use nori_ui::{
        ComboRow, RowGroup,
        canvas::{FontId, TextOptions, sp},
    };

    let runtime = Runtime::new(|| {});
    let theme = Theme::new(Style::Adwaita, false);
    let samples = Rc::new(RefCell::new(Vec::new()));
    let mut tree: Tree<u8, Theme> = Tree::new(
        &runtime,
        || {},
        |mount| {
            let samples = samples.clone();
            mount.component(|_| {
                move |ui, rect, _| {
                    let group = RowGroup::new(&ui.theme);
                    let rows = [0, 1];
                    let row = |i| {
                        ComboRow::new("Upsample method", "Bilinear", i)
                            .subtitle("Filter used when the preview is larger than the video")
                    };
                    let positions: Vec<_> = group
                        .layout(&rows, |&i| row(i).preferred_height(&ui.theme, rect.width()))
                        .collect();
                    samples
                        .borrow_mut()
                        .push((FontId::body().width("Preview"), positions[1].1.start));
                    group.show_layout(ui, rect, positions.into_iter(), |ui, &i, slot| {
                        ui.draw(row(i), slot)
                    });
                }
            })
        },
    );
    let mut render = || {
        tree.render(
            &Canvas::new([410, 440]),
            Rect::from_xywh(0., 0., 410., 440.),
            theme,
            &(),
        )
    };
    render();
    TextOptions::new(1.5).scope(|| {
        assert_eq!(sp(550.), 825.);
        render();
        render();
        TextOptions::default().scope(|| assert_eq!(sp(550.), 550.));
        assert_eq!(sp(550.), 825.);
    });
    render();
    let samples = samples.borrow();
    assert_eq!(samples.len(), 3);
    assert_eq!(samples[0], samples[2]);
    assert!(samples[1].0 > samples[0].0);
    assert!(samples[1].1 > samples[0].1);
}

#[test]
fn narrow_forms_stack_the_label_without_shrinking_the_numeric_field() {
    use nori_ui::{
        canvas::{FontId, TextOptions},
        layout::FormRow,
    };
    for style in Style::ALL {
        let theme = activate(style, false);
        nori_ui::canvas::with_typography(style.typography(), || {
            for scale in [2., 3.5] {
                TextOptions::new(scale).scope(|| {
                    let split = FormRow::measure(396., "Resolution", 380.);
                    let height = FormRow::control_height(&theme);
                    let [label, field] =
                        split.slots(Rect::from_xywh(0., 0., 396., height + split.extra_height));
                    assert!(label.height() >= FontId::body().line_height());
                    assert!(label.bottom() < field.top());
                    assert_eq!(field.width(), 396.);
                    assert_eq!(field.height(), height);
                    assert_eq!(FormRow::measure(900., "Resolution", 380.).extra_height, 0.);
                });
            }
        });
    }
}

#[test]
fn retained_scrollbar_survives_position_reset_and_releases_when_content_fits() {
    use nori_ui::VirtualList;
    use panko::Affine2;
    let theme = activate(Style::Adwaita, false);
    let mut list = VirtualList::default();
    let viewport = Rect::from_xywh(0., 0., 220., 112.);
    let transform = Affine2::from_translation(Vec2::new(30., 20.));
    let thumb = transform.transform_point2(Vec2::new(215., 10.));
    for count in [9, 3] {
        let _ = list.cells(viewport, count, 38., 2., 0.);
        // A retained layer may replay after a search that leaves the same rows.
        if count == 9 {
            list.reset();
        }
        list.scrollbar(&theme, viewport, transform, None);
        if count == 9 {
            assert!(list.begin_drag(thumb));
            assert!(list.drag(thumb + Vec2::new(-300., 200.)));
            assert_eq!(list.offset(), 9. * 38. - 2. - viewport.height());
        } else {
            assert_eq!(list.offset(), 0.);
            assert!(!list.dragging());
            assert!(!list.hit(thumb));
        }
    }
}

#[test]
fn scrollbar_accessibility_tracks_input_between_frames() {
    use nori_ui::{
        VirtualList,
        accesskit::{Action, ActionData, ActionRequest, NodeId, Orientation, Role, TreeId},
        scrollbar,
    };
    let mut list = VirtualList::default();
    let bounds = Rect::from_xywh(0., 0., 220., 100.);
    let transform = panko::Affine2::from_translation(Vec2::new(25., 15.));
    list.set_extent(550., bounds.height());
    list.scrollbar(&activate(Style::Adwaita, false), bounds, transform, None);
    let (node, hit) = scrollbar::accessible_list(&list, "Projects").unwrap();
    assert_eq!(node.role(), Role::ScrollBar);
    assert_eq!(node.orientation(), Some(Orientation::Vertical));
    assert_eq!(node.max_numeric_value(), Some(450.));
    assert_eq!(node.numeric_value_jump(), Some(90.));
    assert!(list.begin_drag(hit.center()));
    let mut request = ActionRequest {
        action: Action::SetValue,
        target_tree: TreeId::ROOT,
        target_node: NodeId(1),
        data: Some(ActionData::NumericValue(42.)),
    };
    assert!(scrollbar::adjust_list(&mut list, &request));
    assert!(!list.dragging());
    request.action = Action::Increment;
    request.data = None;
    for expected in [52., 62.] {
        assert!(scrollbar::adjust_list(&mut list, &request));
        let (node, _) = scrollbar::accessible_list(&list, "Projects").unwrap();
        assert_eq!(node.numeric_value(), Some(expected));
    }
    request.action = Action::SetValue;
    request.data = Some(ActionData::NumericValue(f64::NAN));
    assert!(!scrollbar::adjust_list(&mut list, &request));
    assert_eq!(list.offset(), 62.);
    list.set_extent(bounds.height(), bounds.height());
    assert!(scrollbar::accessible_list(&list, "Projects").is_none());
}

#[test]
fn material_sheet_actions_share_the_circular_corner_centers() {
    use nori_ui::{Sheet, Theme as _};
    let runtime = Runtime::new(|| {});
    let mut tree: Tree<u8, Theme> = Tree::new(
        &runtime,
        || {},
        |mount| {
            mount.component(|_| {
                |ui: &mut nori_ui::Frame<'_, u8, Theme>, panel, _| {
                    let radius = ui.theme.palette().dialog_radius;
                    assert_eq!(
                        ui.painter.corners(panel, radius),
                        ika::draw::Corners::Round(28.)
                    );
                    assert_eq!(ui.theme.alert_style(false).radius, radius);
                    Sheet::show(ui, panel, panel, false, 1).back_button(ui, 2);
                }
            })
        },
    );
    let panel = Rect::from_xywh(10., 12., 360., 320.);
    for dark in [false, true] {
        let theme = Theme::new(Style::MaterialExpressive, dark);
        let radius = theme.palette().dialog_radius;
        tree.render(&Canvas::new([380, 344]), panel, theme, &());
        let bounds = |id| {
            tree.controls()
                .targets()
                .iter()
                .find(|t| t.action == id)
                .unwrap()
                .bounds
        };
        let (close, back) = (bounds(1), bounds(2));
        assert_eq!(close.size(), back.size());
        assert_eq!(back.center(), panel.min + Vec2::splat(radius));
        assert_eq!(
            close.center(),
            Vec2::new(panel.right() - radius, back.center().y)
        );
    }
}

#[test]
fn command_menu_navigation_and_accessibility_use_the_same_items() {
    use nori_ui::{
        Dropdown, DropdownOption, DropdownState,
        accesskit::{HasPopup, Role, Toggled},
        dropdown::DropdownKey as Key,
    };
    let runtime = Runtime::new(|| {});
    let mut tree: Tree<usize, Theme> = Tree::new(
        &runtime,
        || {},
        |mount| {
            mount.component(|_| {
                let mut state = DropdownState::default();
                state.command_menu();
                state.accelerator(0, "Ctrl+O".into());
                state.submenu(2);
                state.checkable(3);
                move |ui, bounds, _: &()| {
                    let choices = ["Open", "Undo", "Add track", "Show tools"];
                    let item = |index: usize| DropdownOption {
                        action: index,
                        label: choices[index],
                        selected: false,
                        disabled: index == 1,
                        trailing_icon: None,
                    };
                    let label = |index| (!item(index).disabled).then_some(item(index).label);
                    state.highlight(0);
                    for (key, expected) in [(Key::Previous, 3), (Key::Next, 0), (Key::Next, 2)] {
                        assert_eq!(state.navigate(key, choices.len(), None, label), None);
                        assert_eq!(state.highlighted, Some(expected));
                    }
                    assert_eq!(
                        state.navigate(Key::OpenSubmenu, choices.len(), None, label),
                        Some(2)
                    );
                    state.pointer_moved(Some(3));
                    assert_eq!(
                        state.navigate(Key::Activate, choices.len(), None, label),
                        Some(3)
                    );
                    Dropdown::indexed(
                        choices.len(),
                        None,
                        Rect::from_xywh(24., 12., 80., 34.),
                        &item,
                    )
                    .show(ui, bounds, &mut state);
                }
            })
        },
    );
    for style in Style::ALL {
        tree.render(
            &Canvas::new([420, 420]),
            Rect::from_xywh(0., 0., 420., 420.),
            activate(style, true),
            &(),
        );
        let items: Vec<_> = tree
            .controls()
            .targets()
            .iter()
            .map(|t| t.accessible_node())
            .collect();
        assert_eq!(items.len(), 4);
        assert_eq!(items[0].role(), Role::MenuItem);
        assert_eq!(items[0].keyboard_shortcut(), Some("Ctrl+O"));
        assert!(items[1].is_disabled());
        assert_eq!(items[2].has_popup(), Some(HasPopup::Menu));
        assert_eq!(items[3].role(), Role::MenuItemCheckBox);
        assert_eq!(items[3].toggled(), Some(Toggled::False));
    }
}

#[test]
fn retained_dropdown_measures_only_new_pages_and_changed_results() {
    use nori_ui::{Dropdown, DropdownOption, DropdownState};
    let runtime = Runtime::new(|| {});
    let calls = Rc::new(Cell::new(0));
    let mut tree: Tree<usize, Theme, usize> = Tree::new(
        &runtime,
        || {},
        |mount| {
            let requested = calls.clone();
            mount.component(move |_| {
                let mut state = DropdownState::default();
                move |ui, bounds, &step: &usize| {
                    if step == 2 {
                        state.reset_results();
                    }

                    let choice = |index| {
                        requested.set(requested.get() + 1);
                        DropdownOption {
                            action: index,
                            label: "Value",
                            selected: false,
                            disabled: false,
                            trailing_icon: None,
                        }
                    };
                    Dropdown::indexed(10000, None, Rect::from_xywh(24., 12., 80., 34.), &choice)
                        .stable_labels()
                        .show(ui, bounds, &mut state);
                }
            })
        },
    );
    for step in 0..3 {
        calls.set(0);
        tree.render(
            &Canvas::new([420, 420]),
            Rect::from_xywh(0., 0., 420., 420.),
            activate(Style::Adwaita, true),
            &step,
        );
        let count = tree.controls().targets().iter().count();
        assert!(count > 1);
        if step == 1 {
            // One enabled check and one request per painted row.
            assert_eq!(calls.get(), count + 1);
        } else {
            assert!(calls.get() > count + 1);
        }
    }
}
