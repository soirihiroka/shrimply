//! XDG desktop portal requests shared by the editor and screen recorder.
use futures_util::StreamExt;
use std::{
    collections::HashMap,
    sync::atomic::{AtomicU32, Ordering},
};
use zbus::{
    Connection, Error, Proxy, Result,
    zvariant::{DynamicType, OwnedObjectPath, OwnedValue},
};

pub const BUS: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
pub const REQUEST: &str = "org.freedesktop.portal.Request";

pub async fn desktop(interface: &'static str) -> Result<Proxy<'static>> {
    Proxy::new_owned(Connection::session().await?, BUS, PATH, interface).await
}

/// Subscribe before the call so even an immediate reply cannot be missed.
/// Keep the path available for callers that cancel an outstanding request.
pub async fn request<B: serde::Serialize + DynamicType>(
    proxy: &Proxy<'_>,
    pending: &mut Option<String>,
    method: &str,
    body: impl FnOnce(String) -> B,
) -> Result<Option<HashMap<String, OwnedValue>>> {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let connection = proxy.connection();
    let sender = connection
        .unique_name()
        .ok_or_else(|| Error::Failure("missing D-Bus sender".into()))?
        .trim_start_matches(':')
        .replace('.', "_");
    let token = format!("shrimply_{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let path = format!("{PATH}/request/{sender}/{token}");
    let handle = Proxy::new(connection, BUS, path.as_str(), REQUEST).await?;
    let mut responses = handle.receive_signal("Response").await?;
    *pending = Some(path.clone());
    let actual: OwnedObjectPath = proxy.call(method, &body(token)).await?;
    if actual.as_str() != path {
        return Err(Error::Failure(format!("unexpected portal handle {actual}")));
    }
    let message = responses
        .next()
        .await
        .ok_or_else(|| Error::Failure("portal disconnected".into()))?;
    *pending = None;
    let (status, values) = message
        .body()
        .deserialize::<(u32, HashMap<String, OwnedValue>)>()?;
    match status {
        0 => Ok(Some(values)),
        1 => Ok(None),
        _ => Err(Error::Failure(format!("desktop portal rejected {method}"))),
    }
}
