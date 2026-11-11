//! Linux: not wired yet (Linux builds are deferred, see the Makefile). Discovery, settings
//! and sessions run; the cursor never crosses to or from a Linux client.
// shortcut: no input on Linux; add evdev capture + uinput injection (docs/architecture.md).

use puppet_application::{
    AppError, AppResult,
    session::InputEvent,
    switcher::{Captured, Foreground},
};
use puppet_domain::{ClientId, Display, MacosSettings, Point};

pub fn prepare() {}

pub fn capture(_on_event: impl FnMut(Captured) -> bool + 'static) -> AppResult<()> {
    Err(AppError::System("keyboard and mouse capture is not available on Linux yet".into()))
}

pub fn grab() {}
pub fn release(_at: Point) {}
pub fn caps_lock() -> bool {
    false
}
pub fn set_caps_lock(_on: bool) {}
pub fn foreground() -> Foreground {
    Foreground::default()
}
pub fn displays(_client: &ClientId) -> AppResult<Vec<Display>> {
    Ok(Vec::new())
}

pub struct Injector;

impl Injector {
    pub fn new(_macos: &MacosSettings) -> AppResult<Self> {
        Err(AppError::System("input injection is not available on Linux yet".into()))
    }
    pub fn configure(&mut self, _macos: &MacosSettings) {}
    pub fn move_to(&mut self, _d: &Display, _x: f64, _y: f64) {}
    pub fn input(&mut self, _e: InputEvent) {}
    pub fn release_all(&mut self) {}
}
