//! Prints the windows and the desktops of the session each time they change. With `activate ID`,
//! `minimize ID` or `show ID` it asks that of a window or of a desktop first.

use std::time::Duration;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (sender, windows) = std::sync::mpsc::channel();
    let control = vesper_windows::watch(move |windows| sender.send(windows).is_ok())?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [action, id] = args.as_slice() {
        // The first ones come empty, before the compositor answers.
        std::thread::sleep(Duration::from_millis(500));
        match action.as_str() {
            "activate" => control.activate(id.parse()?),
            "minimize" => control.minimize(id.parse()?),
            "show" => control.show(id.parse()?),
            _ => return Err("activate, minimize or show".into()),
        }
    }
    while let Ok(session) = windows.recv() {
        println!("{:?}", session.desktops);
        for window in session.windows {
            println!("{window:?} {:?}", control.title(window.id));
        }
    }
    Ok(())
}
