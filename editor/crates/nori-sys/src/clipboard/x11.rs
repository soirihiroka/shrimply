//! X11 keeps the bytes with the selection owner. Serve requests until another
//! application takes ownership, including INCR for payloads over the request limit.
use std::{collections::HashMap, error::Error};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{Event, xproto::*},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        CLIPBOARD,
        TARGETS,
        INCR,
        PNG: b"image/png",
        UTF8_STRING,
        TEXT_PLAIN_UTF8: b"text/plain;charset=utf-8",
        TEXT,
        STRING,
    }
}

pub(super) enum Payload {
    Png(Vec<u8>),
    Text(Vec<u8>),
}

fn endpoint() -> Result<(RustConnection, Atoms, Window), Box<dyn Error>> {
    let (connection, screen) = x11rb::connect(None)?;
    let atoms = Atoms::new(&connection)?.reply()?;
    let owner = connection.generate_id()?;
    connection
        .create_window(
            0,
            owner,
            connection.setup().roots[screen].root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )?
        .check()?;
    Ok((connection, atoms, owner))
}

pub(super) fn publish(payload: Payload) -> Result<(), Box<dyn Error>> {
    let (connection, atoms, owner) = endpoint()?;
    connection
        .set_selection_owner(owner, atoms.CLIPBOARD, CURRENT_TIME)?
        .check()?;
    if connection
        .get_selection_owner(atoms.CLIPBOARD)?
        .reply()?
        .owner
        != owner
    {
        return Err("Could not acquire the X11 clipboard".into());
    }
    std::thread::Builder::new()
        .name("nori-clipboard".into())
        .spawn(move || {
            if let Err(error) = serve(&connection, atoms, payload) {
                eprintln!("X11 clipboard: {error}");
            }
        })?;
    Ok(())
}

fn serve(c: &impl Connection, atoms: Atoms, payload: Payload) -> Result<(), Box<dyn Error>> {
    let (targets, data): (Vec<Atom>, Vec<u8>) = match payload {
        Payload::Png(bytes) => (vec![atoms.TARGETS, atoms.PNG], bytes),
        Payload::Text(bytes) => (
            vec![
                atoms.TARGETS,
                atoms.UTF8_STRING,
                atoms.TEXT_PLAIN_UTF8,
                atoms.TEXT,
                atoms.STRING,
            ],
            bytes,
        ),
    };
    let mut transfers: HashMap<(Window, Atom), (Atom, &[u8])> = HashMap::new();
    // ChangeProperty header including the extended request length.
    let chunk = c.maximum_request_bytes() - 28;
    loop {
        match c.wait_for_event()? {
            Event::SelectionClear(_) => return Ok(()),
            Event::SelectionRequest(r) => {
                let w = r.requestor;
                let mut p = if r.property == NONE {
                    r.target
                } else {
                    r.property
                };
                if r.target == atoms.TARGETS {
                    c.change_property32(PropMode::REPLACE, w, p, AtomEnum::ATOM, &targets)?;
                } else if !targets[1..].contains(&r.target) {
                    p = NONE;
                } else if data.len() <= chunk {
                    c.change_property8(PropMode::REPLACE, w, p, r.target, &data)?;
                } else {
                    let mask = EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY;
                    c.change_window_attributes(
                        w,
                        &ChangeWindowAttributesAux::new().event_mask(mask),
                    )?;
                    transfers.insert((w, p), (r.target, data.as_slice()));
                    c.change_property32(
                        PropMode::REPLACE,
                        w,
                        p,
                        atoms.INCR,
                        &[data.len().try_into()?],
                    )?;
                }
                c.send_event(
                    false,
                    w,
                    EventMask::NO_EVENT,
                    SelectionNotifyEvent {
                        response_type: SELECTION_NOTIFY_EVENT,
                        sequence: 0,
                        time: r.time,
                        requestor: w,
                        selection: r.selection,
                        target: r.target,
                        property: p,
                    },
                )?;
            }
            Event::PropertyNotify(e) if e.state == Property::DELETE => {
                let key = (e.window, e.atom);
                if let Some((target, left)) = transfers.remove(&key) {
                    let (bytes, rest) = left.split_at(chunk.min(left.len()));
                    c.change_property8(PropMode::REPLACE, e.window, e.atom, target, bytes)?;
                    // An empty property terminates the transfer.
                    if !bytes.is_empty() {
                        transfers.insert(key, (target, rest));
                    }
                }
            }
            Event::DestroyNotify(e) => transfers.retain(|(window, _), _| *window != e.window),
            _ => continue,
        }
        c.flush()?;
    }
}

// Ignore unrelated notifications, including our own property deletions. A
// clipboard owner may disappear without replying, so bound the entire read.
fn wait(
    c: &RustConnection,
    deadline: std::time::Instant,
    ready: impl Fn(&Event) -> bool,
) -> Result<(), Box<dyn Error>> {
    use rustix::event::{PollFd, PollFlags, poll};
    c.flush()?;
    loop {
        while let Some(event) = c.poll_for_event()? {
            if ready(&event) {
                return Ok(());
            }
        }
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero()
            || poll(
                &mut [PollFd::new(c.stream(), PollFlags::IN)],
                Some(&remaining.try_into()?),
            )? == 0
        {
            return Err("Clipboard owner did not respond".into());
        }
    }
}

pub(super) fn read(limit: usize, text_only: bool) -> Result<(String, Vec<u8>), Box<dyn Error>> {
    let (c, atoms, window) = endpoint()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let convert = |target: Atom, bytes: usize| -> Result<GetPropertyReply, Box<dyn Error>> {
        c.convert_selection(window, atoms.CLIPBOARD, target, target, CURRENT_TIME)?;
        wait(
            &c,
            deadline,
            |event| matches!(event, Event::SelectionNotify(e) if e.target == target),
        )?;
        let data = c
            .get_property(
                true,
                window,
                target,
                AtomEnum::ANY,
                0,
                bytes.div_ceil(4).min(u32::MAX as usize) as u32,
            )?
            .reply()?;
        if data.type_ == NONE {
            return Err(super::EMPTY.into());
        }
        if data.bytes_after != 0 {
            return Err(super::TOO_LARGE.into());
        }
        Ok(data)
    };
    let targets = convert(atoms.TARGETS, 64 * 1024)?;
    let names = targets
        .value32()
        .ok_or(super::EMPTY)?
        .map(|atom| Ok((atom, c.get_atom_name(atom)?)))
        .collect::<Result<Vec<_>, x11rb::errors::ConnectionError>>()?;
    let formats: Vec<_> = names
        .into_iter()
        .filter_map(|(atom, cookie)| {
            Some((atom, String::from_utf8(cookie.reply().ok()?.name).ok()?))
        })
        .collect();
    let mime = super::preferred(formats.iter().map(|(_, name)| name.as_str()), text_only)?;
    let target = formats
        .iter()
        .find(|(_, name)| name == mime)
        .expect("offered target")
        .0;
    let data = convert(target, limit.max(4))?;
    let bytes = if data.type_ == atoms.INCR {
        let mut bytes = Vec::new();
        loop {
            wait(
                &c,
                deadline,
                |event| matches!(event, Event::PropertyNotify(e) if e.atom == target && e.state == Property::NEW_VALUE),
            )?;
            let remaining = limit - bytes.len();
            let part = c
                .get_property(
                    true,
                    window,
                    target,
                    AtomEnum::ANY,
                    0,
                    remaining.div_ceil(4).max(1).min(u32::MAX as usize) as u32,
                )?
                .reply()?;
            if part.bytes_after != 0 || part.value.len() > remaining {
                return Err(super::TOO_LARGE.into());
            }
            if part.value.is_empty() {
                break;
            }
            bytes.extend_from_slice(&part.value);
        }
        bytes
    } else {
        if data.value.len() > limit {
            return Err(super::TOO_LARGE.into());
        }
        data.value
    };
    Ok((mime.to_owned(), bytes))
}
