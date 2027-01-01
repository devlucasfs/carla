use std::process::{Command, Stdio};

/// Opens an address, or a file, in the browser of who is using it. False when there is no way to.
pub fn open(what: &str) -> bool {
    let ways: &[&[&str]] = if cfg!(windows) {
        &[&["rundll32", "url.dll,FileProtocolHandler"]]
    } else if cfg!(target_os = "macos") {
        &[&["open"]]
    } else {
        &[&["xdg-open"], &["gio", "open"], &["x-www-browser"]]
    };
    ways.iter().any(|way| {
        let child = Command::new(way[0]).args(&way[1..]).arg(what)
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
            .spawn();
        // some stay open for as long as the browser, and nobody waits for them
        child.map(|mut child| _ = std::thread::spawn(move || child.wait())).is_ok()
    })
}
