//! Starts the real window server of pine-docket and talks to it like a browser would.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::thread;

use pine_docket::app::App;
use pine_docket::gui::Server;

fn fetch(port: u16, method: &str, target: &str, body: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    let request = format!(
        "{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).expect("send");
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).expect("read");
    String::from_utf8_lossy(&answer).into_owned()
}

#[test]
fn the_window_adds_an_entry_and_lists_it() {
    let dir: PathBuf = std::env::temp_dir().join(format!("pine-docket-gui-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let server = Server::bind(0).expect("bind");
    let (port, token) = (server.port(), server.token().to_owned());
    thread::scope(|scope| {
        scope.spawn(|| {
            let mut app = App::new(dir.join("list.data"));
            server
                .serve(Some(5), move |request| app.handle(request))
                .expect("serve");
        });
        let page = fetch(port, "GET", &format!("/?t={token}"), "");
        assert!(
            page.starts_with("HTTP/1.1 200") && page.contains("Content-Security-Policy"),
            "{page}"
        );
        let added = fetch(
            port,
            "POST",
            &format!("/api/add?t={token}"),
            "title=first+entry",
        );
        assert!(added.contains("first entry"), "{added}");
        let listed = fetch(port, "GET", &format!("/api/items?t={token}"), "");
        assert!(listed.contains("\"total\":1"), "{listed}");
        assert!(fetch(port, "GET", "/api/items", "").starts_with("HTTP/1.1 404"));
        assert!(fetch(port, "POST", "/api/remove?t=bad", "id=1").starts_with("HTTP/1.1 404"));
    });
    std::fs::remove_dir_all(&dir).ok();
}
