use std::sync::Once;

use gtk::{gdk, gio, glib, prelude::*};

/// The private project file payload, available as a native value or MIME data.
#[derive(Clone, glib::Boxed)]
#[boxed_type(name = "ShrimplyProjectFileDrag")]
pub struct ProjectFileDrag(pub String);

impl ProjectFileDrag {
    pub fn provider(self, mime: &str) -> gdk::ContentProvider {
        gdk::ContentProvider::new_union(&[
            gdk::ContentProvider::for_value(&self.to_value()),
            gdk::ContentProvider::for_bytes(mime, &glib::Bytes::from(self.0.as_bytes())),
        ])
    }

    pub fn register_deserializer(mime: &str) {
        static REGISTER: Once = Once::new();
        const MAX_PAYLOAD_BYTES: usize = 64 * 1024;
        REGISTER.call_once(|| {
            gdk::content_register_deserializer::<(), _>(mime, Self::static_type(), |data, _| {
                let data = data.clone();
                glib::spawn_future_local(async move {
                    let result = data
                        .input_stream()
                        .read_all_future(vec![0; MAX_PAYLOAD_BYTES], data.priority())
                        .await;
                    match result {
                        Err((_, error)) | Ok((_, _, Some(error))) => data.return_error(error),
                        Ok((mut bytes, read, None)) if read < bytes.len() => {
                            bytes.truncate(read);
                            match String::from_utf8(bytes) {
                                Ok(payload) => {
                                    data.set_value(Self(payload).to_value());
                                    data.return_success();
                                }
                                Err(error) => data.return_error(glib::Error::new(
                                    gio::IOErrorEnum::InvalidData,
                                    &error.to_string(),
                                )),
                            }
                        }
                        Ok(_) => data.return_error(glib::Error::new(
                            gio::IOErrorEnum::InvalidData,
                            "Project file drag payload is too large",
                        )),
                    }
                });
            });
        });
    }
}
