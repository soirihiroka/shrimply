use ebi_lang::{FileSources, Reload, Session};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::{Arc, atomic::{AtomicUsize, Ordering}},
};

#[test]
fn remote_csv_and_png_share_a_session_cache_and_refetch_on_restart() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let requests = Arc::new(AtomicUsize::new(0));
    let seen = requests.clone();
    let next = Arc::new(AtomicUsize::new(1));
    let version = next.clone();
    let server = std::thread::spawn(move || {
        for stream in listener.incoming().take(6) {
            let mut stream = stream.unwrap();
            let mut first = String::new();
            let mut reader = BufReader::new(&mut stream);
            reader.read_line(&mut first).unwrap();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" { break; }
            }
            let csv = format!("value\n{}\n", version.load(Ordering::SeqCst));
            let path = first.split_whitespace().nth(1).unwrap();
            let body: &[u8] = match path {
                "/values.csv?version=1.2" => csv.as_bytes(),
                "/image?raw=1" => include_bytes!("../../../tests/fixtures/media-sample.png"),
                other => panic!("unexpected path {other:?}"),
            };
            seen.fetch_add(1, Ordering::SeqCst);
            write!(stream, "HTTP/1.1 200 OK\r\nCache-Control: no-cache\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
            stream.write_all(body).unwrap();
        }
    });
    let temp = tempfile::tempdir().unwrap();
    let entry = temp.path().join("main.ebi");
    let write_source = |offset| {
        std::fs::write(&entry, format!(r#"
type Sample = {{ value: Number }}
let rows = read<List<Sample, 1>>("{origin}/values.csv?version=1.2#chart")
let image = read<Texture>("{origin}/image?raw=1")
assert(image.size() == [160, 96])
wait(rows[0].value * 1s + {offset}s)
"#)).unwrap();
    };
    let duration = |session: &mut Session, files: &FileSources| {
        match session.poll(files) {
            Reload::Updated { prepared, .. } => prepared.animation.duration,
            Reload::Failed { diagnostic, .. } => panic!("{diagnostic}"),
            Reload::Unchanged => panic!("expected a new animation"),
        }
    };
    write_source(1);
    let files = FileSources::new(temp.path()).unwrap();
    let mut session = Session::new("main.ebi");
    assert_eq!(duration(&mut session, &files), 2.into());
    assert_eq!(requests.load(Ordering::SeqCst), 2);
    next.store(3, Ordering::SeqCst);
    write_source(2);
    assert_eq!(duration(&mut session, &files), 3.into());
    assert_eq!(requests.load(Ordering::SeqCst), 2);
    let restarted = FileSources::new(temp.path()).unwrap();
    let mut session = Session::new("main.ebi");
    assert_eq!(duration(&mut session, &restarted), 5.into());
    assert_eq!(requests.load(Ordering::SeqCst), 4);
    next.store(4, Ordering::SeqCst);
    restarted.clear_downloads();
    assert_eq!(duration(&mut session, &restarted), 6.into());
    assert_eq!(requests.load(Ordering::SeqCst), 6);
    server.join().unwrap();
}
