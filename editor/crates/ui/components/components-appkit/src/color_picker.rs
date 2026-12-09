mod selection;

use crate::{ActionButton, action, column_append, column_stack, inset, row_stack};
use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::{ClassType, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSBackingStoreType, NSBeep, NSBezelStyle, NSBox, NSBoxType, NSButton,
    NSButtonType, NSCellImagePosition, NSColor, NSColorSampler, NSColorSpace, NSColorWell,
    NSControlStateValueOff, NSControlStateValueOn, NSLayoutAttribute, NSTextField, NSView,
    NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSEdgeInsets, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
    NSUserDefaults, ns_string,
};
use panko::{Color, parse_css_color};
use selection::{SelectionView, swatch_image};
use shrimply_components_core::color::{Hsva, PALETTE, RECENT_LIMIT, color_hex, remember_color};
use shrimply_components_core::math::ColorSelection;
use shrimply_i18n::text;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const PALETTE_ROWS: usize = 5;
const SWATCH_SIZE: NSSize = NSSize::new(48.0, 32.0);
const SAMPLE_SIZE: NSSize = NSSize::new(18.0, 18.0);
const RECENT_KEY: &str = "RecentPickerColors";

pub struct ColorPickerBuilder {
    color: Color<u8>,
    title: String,
    with_alpha: bool,
}

struct OpenPicker {
    sheet: Weak<NSWindow>,
    preview: Weak<NSColorWell>,
}

pub struct PickerIvars {
    color: Cell<Color<u8>>,
    open: RefCell<Option<OpenPicker>>,
}

define_class!(
    #[unsafe(super(NSButton))]
    #[thread_kind = MainThreadOnly]
    #[ivars = PickerIvars]
    pub struct ColorPicker;

    unsafe impl NSObjectProtocol for ColorPicker {}

    impl ColorPicker {
        #[unsafe(method(viewDidMoveToWindow))]
        fn view_did_move_to_window(&self) {
            unsafe { let _: () = msg_send![super(self), viewDidMoveToWindow]; }
            if self.window().is_none() {
                self.cancel();
            }
        }
    }
);

impl ColorPicker {
    pub fn builder(color: Color<u8>) -> ColorPickerBuilder {
        ColorPickerBuilder {
            color,
            title: text("Select color").into_owned(),
            with_alpha: true,
        }
    }

    pub fn view(&self) -> &NSButton {
        self.as_super()
    }

    pub fn is_active(&self) -> bool {
        self.ivars()
            .open
            .borrow()
            .as_ref()
            .and_then(|open| open.sheet.load())
            .is_some_and(|sheet| sheet.sheetParent().is_some())
    }

    pub fn cancel(&self) {
        if let Some(open) = self.ivars().open.take() {
            if let Some(preview) = open.preview.load() {
                preview.deactivate();
            }
            if let Some(sheet) = open.sheet.load()
                && let Some(parent) = sheet.sheetParent()
            {
                parent.endSheet(&sheet);
            }
        }
    }

    fn update_sample(&self, with_alpha: bool) {
        let color = self.ivars().color.get();
        self.setTitle(&NSString::from_str(&color_hex(color, with_alpha)));
        self.setImage(Some(&swatch_image(
            color,
            SAMPLE_SIZE,
            SAMPLE_SIZE.height / 2.0,
            false,
        )));
    }
}

impl ColorPickerBuilder {
    pub fn title(mut self, title: &str) -> Self {
        if !title.is_empty() {
            self.title = title.to_owned();
        }
        self
    }

    pub fn with_alpha(mut self, with_alpha: bool) -> Self {
        self.with_alpha = with_alpha;
        self
    }

    pub fn build(
        self,
        on_change: impl Fn(Color<u8>) + 'static,
        mtm: MainThreadMarker,
    ) -> Retained<ColorPicker> {
        let Self {
            mut color,
            title,
            with_alpha,
        } = self;
        if !with_alpha {
            color.a = u8::MAX;
        }
        let button = ColorPicker::alloc(mtm).set_ivars(PickerIvars {
            color: Cell::new(color),
            open: RefCell::new(None),
        });
        let button: Retained<ColorPicker> =
            unsafe { msg_send![super(button), initWithFrame: NSRect::ZERO] };
        button.setBezelStyle(NSBezelStyle::Push);
        button.setImagePosition(NSCellImagePosition::ImageLeading);
        button.setImageHugsTitle(true);
        button.setAccessibilityLabel(Some(&NSString::from_str(&title)));
        button.update_sample(with_alpha);
        let on_change = Rc::new(on_change);
        action::attach(
            &button,
            move |sender| {
                let button = sender
                    .downcast_ref::<ColorPicker>()
                    .expect("color picker sender");
                if let Some(parent) = button.window()
                    && parent.attachedSheet().is_none()
                {
                    show_picker(button, &parent, &title, with_alpha, on_change.clone());
                }
            },
            mtm,
        );
        button
    }
}

struct Draft {
    value: Cell<Hsva>,
    with_alpha: bool,
    hex: Weak<NSTextField>,
    preview: Weak<NSColorWell>,
    fields: RefCell<Vec<Weak<SelectionView>>>,
    swatches: RefCell<Vec<(Color<u8>, Weak<NSButton>)>>,
}

impl Draft {
    fn update(&self, mut value: Hsva) {
        if !self.with_alpha {
            value.alpha = 1.0;
        }
        self.value.set(value);
        let color = value.color();
        if let Some(hex) = self.hex.load() {
            hex.setStringValue(&NSString::from_str(&color_hex(color, self.with_alpha)));
            hex.setTextColor(Some(&NSColor::controlTextColor()));
        }
        if let Some(preview) = self.preview.load() {
            preview.setColor(&native_color(color));
        }
        for field in self.fields.borrow().iter().filter_map(Weak::load) {
            field.setNeedsDisplay(true);
        }
        for (sample, button) in self.swatches.borrow().iter() {
            if let Some(button) = button.load() {
                button.setState(if *sample == color {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
            }
        }
    }

    fn select(&self, color: Color<u8>) {
        self.update(self.value.get().update_color(color));
    }

    fn apply_hex(&self, hex: &NSTextField) -> bool {
        if let Some(color) = parse_css_color(hex.stringValue().to_string().trim()) {
            self.select(color);
            true
        } else {
            hex.setTextColor(Some(&NSColor::systemRedColor()));
            false
        }
    }
}

fn show_picker(
    button: &ColorPicker,
    parent: &NSWindow,
    title: &str,
    with_alpha: bool,
    on_change: Rc<dyn Fn(Color<u8>)>,
) {
    let mtm = button.mtm();
    let initial = button.ivars().color.get();
    let preview = NSColorWell::new(mtm);
    preview.setSupportsAlpha(with_alpha);
    preview.setToolTip(Some(&NSString::from_str(&text("Select color"))));
    let hex = NSTextField::textFieldWithString(ns_string!(""), mtm);
    let hex_label = NSString::from_str(&text("Hexadecimal color"));
    hex.setAccessibilityLabel(Some(&hex_label));
    hex.setToolTip(Some(&hex_label));
    hex.cell()
        .expect("hex text field cell")
        .setSendsActionOnEndEditing(true);
    let draft = Rc::new(Draft {
        value: Cell::new(Hsva::from_color(initial)),
        with_alpha,
        hex: Weak::new(&*hex),
        preview: Weak::new(&*preview),
        fields: RefCell::default(),
        swatches: RefCell::default(),
    });
    action::attach(
        &hex,
        {
            let draft = draft.clone();
            move |control| {
                draft.apply_hex(control.downcast_ref::<NSTextField>().expect("hex sender"));
            }
        },
        mtm,
    );
    action::attach(
        &preview,
        {
            let draft = draft.clone();
            move |control| {
                let preview = control
                    .downcast_ref::<NSColorWell>()
                    .expect("color well sender");
                if let Some(color) = srgb(&preview.color()) {
                    draft.select(color);
                }
            }
        },
        mtm,
    );

    let values = row_stack(8.0, mtm);
    values.addArrangedSubview(&preview);
    values.addArrangedSubview(&hex);
    let plane = row_stack(10.0, mtm);
    for (control, label) in [
        (ColorSelection::Hue, "Hue"),
        (ColorSelection::Plane, "Saturation and value"),
    ] {
        plane.addArrangedSubview(&SelectionView::new(control, label, draft.clone(), mtm));
    }
    let selection = column_stack(10.0, mtm);
    column_append(&selection, &values);
    selection.addArrangedSubview(&plane);
    if with_alpha {
        let row = row_stack(0.0, mtm);
        row.addArrangedSubview(&NSView::new(mtm));
        row.addArrangedSubview(&SelectionView::new(
            ColorSelection::Alpha,
            "Alpha",
            draft.clone(),
            mtm,
        ));
        column_append(&selection, &row);
    }

    let palette = row_stack(2.0, mtm);
    for colors in PALETTE.chunks(PALETTE_ROWS) {
        let column = column_stack(2.0, mtm);
        for (name, color) in colors {
            column.addArrangedSubview(&swatch(*color, &text(name), &draft, mtm));
        }
        palette.addArrangedSubview(&column);
    }
    let recent = row_stack(6.0, mtm);
    for color in recent_colors() {
        if with_alpha || color.a == u8::MAX {
            recent.addArrangedSubview(&swatch(color, &color_hex(color, with_alpha), &draft, mtm));
        }
    }
    let presets = column_stack(6.0, mtm);
    presets.addArrangedSubview(&palette);
    presets.addArrangedSubview(&NSTextField::labelWithString(
        &NSString::from_str(&text("Recent")),
        mtm,
    ));
    presets.addArrangedSubview(&recent);
    let divider = NSBox::new(mtm);
    divider.setBoxType(NSBoxType::Separator);
    divider
        .widthAnchor()
        .constraintEqualToConstant(1.0)
        .setActive(true);
    divider
        .heightAnchor()
        .constraintEqualToAnchor(&selection.heightAnchor())
        .setActive(true);
    let body = row_stack(22.0, mtm);
    body.setAlignment(NSLayoutAttribute::Top);
    body.addArrangedSubview(&selection);
    body.addArrangedSubview(&divider);
    body.addArrangedSubview(&presets);

    let footer = row_stack(8.0, mtm);
    let sampler = ActionButton::symbol(
        "color-select-symbolic",
        &text("Pick a color from the screen"),
        {
            let draft = Rc::downgrade(&draft);
            move || {
                let draft = draft.clone();
                let selected = RcBlock::new(move |color: *mut NSColor| {
                    if let Some(draft) = draft.upgrade()
                        && let Some(color) = unsafe { color.as_ref() }.and_then(srgb)
                    {
                        draft.select(color);
                    }
                });
                unsafe { NSColorSampler::new().showSamplerWithSelectionHandler(&selected) };
            }
        },
        mtm,
    );
    let cancel = ActionButton::new(
        &text("Cancel"),
        {
            let button = Weak::new(button);
            move || {
                if let Some(button) = button.load() {
                    button.cancel();
                }
            }
        },
        mtm,
    );
    cancel.view().setKeyEquivalent(ns_string!("\u{1b}"));
    let confirm = ActionButton::new(
        &text("Confirm color"),
        {
            let button = Weak::new(button);
            let draft = draft.clone();
            move || {
                let Some(button) = button.load() else { return };
                let Some(hex) = draft.hex.load() else { return };
                if let Some(window) = hex.window() {
                    window.makeFirstResponder(None);
                }
                if !draft.apply_hex(&hex) {
                    NSBeep();
                    if let Some(window) = hex.window() {
                        window.makeFirstResponder(Some(&hex));
                    }
                    return;
                }
                let color = draft.value.get().color();
                button.cancel();
                if button.window().is_none() || button.isHiddenOrHasHiddenAncestor() {
                    return;
                }
                save_recent(color);
                if button.ivars().color.replace(color) != color {
                    button.update_sample(with_alpha);
                    on_change(color);
                }
            }
        },
        mtm,
    );
    confirm.view().setKeyEquivalent(ns_string!("\r"));
    footer.addArrangedSubview(sampler.view());
    footer.addArrangedSubview(&NSView::new(mtm));
    footer.addArrangedSubview(cancel.view());
    footer.addArrangedSubview(confirm.view());

    draft.update(draft.value.get());
    let content = column_stack(16.0, mtm);
    content.addArrangedSubview(&body);
    column_append(&content, &footer);
    let root = inset(
        &content,
        NSEdgeInsets {
            top: 18.0,
            left: 24.0,
            bottom: 18.0,
            right: 24.0,
        },
        mtm,
    );
    let sheet = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            NSRect::new(NSPoint::ZERO, root.fittingSize()),
            NSWindowStyleMask::Titled,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    unsafe { sheet.setReleasedWhenClosed(false) };
    sheet.setTitle(&NSString::from_str(title));
    sheet.setContentView(Some(&root));
    sheet.setInitialFirstResponder(Some(&hex));
    button.ivars().open.replace(Some(OpenPicker {
        sheet: Weak::new(&*sheet),
        preview: Weak::new(&*preview),
    }));
    parent.beginSheet_completionHandler(&sheet, None);
}

fn swatch(
    color: Color<u8>,
    label: &str,
    draft: &Rc<Draft>,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let label = NSString::from_str(label);
    let button = unsafe {
        NSButton::buttonWithImage_target_action(
            &swatch_image(color, SWATCH_SIZE, 4.0, false),
            None,
            None,
            mtm,
        )
    };
    button.setBordered(false);
    button.setButtonType(NSButtonType::OnOff);
    button.setAlternateImage(Some(&swatch_image(color, SWATCH_SIZE, 4.0, true)));
    button.setToolTip(Some(&label));
    button.setAccessibilityLabel(Some(&label));
    action::attach(
        &button,
        {
            let draft = draft.clone();
            move |_| draft.select(color)
        },
        mtm,
    );
    draft
        .swatches
        .borrow_mut()
        .push((color, Weak::new(&*button)));
    button
}

fn recent_colors() -> Vec<Color<u8>> {
    NSUserDefaults::standardUserDefaults()
        .stringArrayForKey(ns_string!(RECENT_KEY))
        .into_iter()
        .flat_map(|colors| colors.into_iter().take(RECENT_LIMIT))
        .filter_map(|color| parse_css_color(&color.to_string()))
        .collect()
}

fn save_recent(color: Color<u8>) {
    let mut colors = recent_colors();
    remember_color(&mut colors, color);
    let values: Vec<_> = colors
        .into_iter()
        .map(|color| NSString::from_str(&color_hex(color, true)))
        .collect();
    let values = NSArray::from_retained_slice(&values);
    // The array contains only strings and is valid property-list data.
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .setObject_forKey(Some(&values), ns_string!(RECENT_KEY))
    };
}

fn native_color(color: Color<u8>) -> Retained<NSColor> {
    let [r, g, b, a] = color
        .to_array()
        .map(|value| f64::from(value) / f64::from(u8::MAX));
    NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, a)
}

fn srgb(color: &NSColor) -> Option<Color<u8>> {
    let color = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    Some(Color::from_srgba([
        color.redComponent() as f32,
        color.greenComponent() as f32,
        color.blueComponent() as f32,
        color.alphaComponent() as f32,
    ]))
}
