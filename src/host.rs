//! Keep the tray, portal sessions and UI on a single event loop. Only the
//! microphone/recognizer is a child, so closing the panel retains session keys.
use anyhow::Result;

pub fn send(command: &'static str) {
    crate::dispatch(move |app| app.command(command));
}

pub fn run(hidden: bool) -> Result<()> {
    slint::BackendSelector::new().select()?;
    slint::invoke_from_event_loop(move || {
        if let Err(e) = crate::init_panel(hidden) {
            eprintln!("启动失败: {e:#}");
            let _ = slint::quit_event_loop();
        }
    })?;
    slint::run_event_loop_until_quit()?;
    crate::with_app(|app| app.stop());
    Ok(())
}
