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
    use shrimply_components_core::color::{PALETTE, color_label};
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
    #[derive(Clone, Copy)]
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
                            label: "Locale",
                            selected: index == COUNT - 1,
                            disabled: false,
                        }
                    };
                    Dropdown::indexed(
                        COUNT,
                        Some(COUNT - 1),
                        Rect::from_xywh(80., 112., 120., 32.),
                        &item,
                    )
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
    field.set_preedit("日本", Some((6, 6)));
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
    use nori::split::Axis;
    use nori_ui::scale::Scale;

    let runtime = Runtime::new(|| {});
    Tree::new(
        &runtime,
        || {},
        |mount| {
            mount.component(|_| {
                |ui, bounds, fraction: &f32| {
                    ui.draw(
                        Scale {
                            action: 1,
                            label: "Playback",
                            axis: Axis::Horizontal,
                            fraction: *fraction,
                        },
                        bounds,
                    );
                }
            })
        },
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
    assert_eq!(grab.update(Vec2::new(14., 24.), false), 0.01);
    assert_eq!(grab.update(Vec2::new(3., 24.), false), 0.);
    let mut page = start.begin(bounds.center(), true, 0.1);
    assert_eq!(page.update(bounds.center(), true), 0.1);
    assert_eq!(page.live_fraction, Some(0.1));
    let mut drag = start.begin(Vec2::new(0., 24.), false, 0.1);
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
