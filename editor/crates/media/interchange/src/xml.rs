//! In-memory XML documents and independently prepared, balanced fragments.
use quick_xml::{
    Writer,
    events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event},
};
use std::fmt::Display;

pub(crate) struct Xml {
    writer: Writer<Vec<u8>>,
    open: Vec<&'static str>,
}

impl Default for Xml {
    fn default() -> Self {
        Self {
            writer: Writer::new(Vec::new()),
            open: Vec::new(),
        }
    }
}

impl Xml {
    pub(crate) fn document(doctype: Option<&str>) -> Self {
        let mut xml = Self::default();
        xml.event(Event::Decl(BytesDecl::new("1.0", Some("utf-8"), None)));
        if let Some(name) = doctype {
            xml.event(Event::DocType(BytesText::new(name)));
        }
        xml
    }

    fn event(&mut self, event: Event<'_>) {
        self.writer.write_event(event).expect("writing XML to Vec");
    }

    pub(crate) fn start(&mut self, tag: &'static str, attrs: &[(&str, &str)]) {
        self.event(Event::Start(
            BytesStart::new(tag).with_attributes(attrs.iter().copied()),
        ));
        self.open.push(tag);
    }

    pub(crate) fn end(&mut self) {
        let tag = self.open.pop().expect("unmatched XML end");
        self.event(Event::End(BytesEnd::new(tag)));
    }

    pub(crate) fn empty(&mut self, tag: &str, attrs: &[(&str, &str)]) {
        self.empty_element(BytesStart::new(tag).with_attributes(attrs.iter().copied()));
    }

    pub(crate) fn empty_element(&mut self, tag: BytesStart<'_>) {
        self.event(Event::Empty(tag));
    }

    pub(crate) fn text(&mut self, value: impl Display) {
        self.event(Event::Text(BytesText::new(&value.to_string())));
    }

    fn into_bytes(self) -> Vec<u8> {
        assert!(self.open.is_empty(), "unfinished XML");
        self.writer.into_inner()
    }

    pub(crate) fn append(&mut self, fragment: Xml) {
        self.writer.get_mut().append(&mut fragment.into_bytes());
    }

    pub(crate) fn fragment(self) -> String {
        String::from_utf8(self.into_bytes()).expect("UTF-8 XML")
    }

    pub(crate) fn finish(self) -> Result<String, String> {
        let mut xml = self.fragment();
        // Escaping does not make forbidden XML 1.0 characters representable.
        if let Some(c) = xml.chars().find(|&c| matches!(c, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}')) {
            return Err(format!("XML 1.0 cannot represent U+{:04X}", c as u32));
        }
        xml.push('\n');
        Ok(xml)
    }
}

#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
impl Xml {
    pub(crate) fn element(&mut self, tag: &str, value: impl Display) {
        self.writer
            .create_element(tag)
            .write_text_content(BytesText::new(&value.to_string()))
            .expect("writing XML to Vec");
    }

    pub(crate) fn group(&mut self, tag: &'static str, content: impl FnOnce(&mut Self)) {
        self.start(tag, &[]);
        content(self);
        self.end();
    }
}
