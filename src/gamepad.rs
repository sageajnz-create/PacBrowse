use crate::events::UserEvent;
use serde::Serialize;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tao::event_loop::EventLoopProxy;

#[derive(Debug, Clone, Default)]
pub struct GamepadSnapshot {
    pub connected: bool,
    pub name: Arc<str>,
    pub lx: f32,
    pub ly: f32,
    pub rx: f32,
    pub ry: f32,
    pub lt: f32,
    pub rt: f32,
    pub dpad_up: bool,
    pub dpad_down: bool,
    pub dpad_left: bool,
    pub dpad_right: bool,
    pub a: bool,
    pub b: bool,
    pub x: bool,
    pub y: bool,
    pub lb: bool,
    pub rb: bool,
    pub start: bool,
    pub select: bool,
    pub l3: bool,
    pub r3: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GamepadEvent {
    ConnectionChanged { connected: bool, name: String },
    Button { button: &'static str, pressed: bool, repeat: bool },
    Analog { lx: f32, ly: f32, rx: f32, ry: f32, dt_ms: u32 },
}

#[cfg(test)]
pub fn apply_deadzone(raw: f32, deadzone: f32) -> f32 {
    let abs = raw.abs();
    if abs <= deadzone {
        0.0
    } else {
        let scaled = ((abs - deadzone) / (1.0 - deadzone)).clamp(0.0, 1.0);
        if raw < 0.0 { -scaled } else { scaled }
    }
}

pub fn apply_radial_deadzone(x: f32, y: f32, deadzone: f32) -> (f32, f32) {
    let mag = x.hypot(y);
    if mag <= deadzone || mag < 1e-6 {
        return (0.0, 0.0);
    }
    let scaled = ((mag - deadzone) / (1.0 - deadzone)).clamp(0.0, 1.0);
    let factor = scaled / mag;
    (x * factor, y * factor)
}

pub fn start_gamepad_thread(proxy: EventLoopProxy<UserEvent>) {
    std::thread::Builder::new()
        .name("pacbrowse-gamepad".to_string())
        .spawn(move || run_loop(proxy))
        .ok();
}

struct RepeatTracker {
    held: bool,
    last_fire: Instant,
    initial_delay: bool,
}

impl Default for RepeatTracker {
    fn default() -> Self {
        Self {
            held: false,
            last_fire: Instant::now(),
            initial_delay: true,
        }
    }
}

impl RepeatTracker {
    fn update(
        &mut self,
        pressed: bool,
        now: Instant,
        button: &'static str,
        repeatable: bool,
        proxy: &EventLoopProxy<UserEvent>,
    ) {
        if pressed != self.held {
            self.held = pressed;
            self.last_fire = now;
            self.initial_delay = true;
            let _ = proxy.send_event(UserEvent::Gamepad(GamepadEvent::Button {
                button,
                pressed,
                repeat: false,
            }));
        } else if pressed && repeatable {
            let wait = if self.initial_delay {
                Duration::from_millis(340)
            } else {
                Duration::from_millis(125)
            };
            if now.duration_since(self.last_fire) >= wait {
                self.last_fire = now;
                self.initial_delay = false;
                let _ = proxy.send_event(UserEvent::Gamepad(GamepadEvent::Button {
                    button,
                    pressed: true,
                    repeat: true,
                }));
            }
        }
    }
}

fn run_loop(proxy: EventLoopProxy<UserEvent>) {
    let mut backend = PlatformBackend::new();
    let mut was_connected = false;
    let mut last_tick = Instant::now();
    let mut was_moving = false;
    // Coalescing state for analog stick events: only forward a change when the
    // stick actually moved (deadband) and at most ~60 times per second, instead
    // of flooding the UI thread with 125 WebView script calls per second.
    let mut last_analog = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut last_analog_at = Instant::now() - Duration::from_millis(100);

    let mut rt_up = RepeatTracker::default();
    let mut rt_down = RepeatTracker::default();
    let mut rt_left = RepeatTracker::default();
    let mut rt_right = RepeatTracker::default();
    let mut rt_a = RepeatTracker::default();
    let mut rt_b = RepeatTracker::default();
    let mut rt_x = RepeatTracker::default();
    let mut rt_y = RepeatTracker::default();
    let mut rt_lb = RepeatTracker::default();
    let mut rt_rb = RepeatTracker::default();
    let mut rt_lt = RepeatTracker::default();
    let mut rt_rt = RepeatTracker::default();
    let mut rt_start = RepeatTracker::default();
    let mut rt_select = RepeatTracker::default();
    let mut rt_l3 = RepeatTracker::default();
    let mut rt_r3 = RepeatTracker::default();

    loop {
        let now = Instant::now();
        let dt_ms = now.duration_since(last_tick).as_millis().clamp(1, 100) as u32;
        last_tick = now;

        let snap = backend.poll();
        if snap.connected != was_connected {
            was_connected = snap.connected;
            let _ = proxy.send_event(UserEvent::Gamepad(GamepadEvent::ConnectionChanged {
                connected: snap.connected,
                name: snap.name.to_string(),
            }));
        }

        if snap.connected {
            let (lx, ly) = apply_radial_deadzone(snap.lx, snap.ly, 0.16);
            let (rx, ry) = apply_radial_deadzone(snap.rx, snap.ry, 0.16);

            rt_up.update(snap.dpad_up, now, "dpad_up", true, &proxy);
            rt_down.update(snap.dpad_down, now, "dpad_down", true, &proxy);
            rt_left.update(snap.dpad_left, now, "dpad_left", true, &proxy);
            rt_right.update(snap.dpad_right, now, "dpad_right", true, &proxy);
            rt_a.update(snap.a, now, "a", false, &proxy);
            rt_b.update(snap.b, now, "b", false, &proxy);
            rt_x.update(snap.x, now, "x", true, &proxy);
            rt_y.update(snap.y, now, "y", false, &proxy);
            rt_lb.update(snap.lb, now, "lb", true, &proxy);
            rt_rb.update(snap.rb, now, "rb", true, &proxy);
            rt_lt.update(snap.lt > 0.55, now, "lt", false, &proxy);
            rt_rt.update(snap.rt > 0.55, now, "rt", false, &proxy);
            rt_start.update(snap.start, now, "start", false, &proxy);
            rt_select.update(snap.select, now, "select", false, &proxy);
            rt_l3.update(snap.l3, now, "l3", false, &proxy);
            rt_r3.update(snap.r3, now, "r3", false, &proxy);

            let moving = lx != 0.0 || ly != 0.0 || rx != 0.0 || ry != 0.0;
            let changed = (lx - last_analog.0).abs() > 0.02
                || (ly - last_analog.1).abs() > 0.02
                || (rx - last_analog.2).abs() > 0.02
                || (ry - last_analog.3).abs() > 0.02;
            let due = last_analog_at.elapsed() >= Duration::from_millis(16);
            // Always flush the final zero event on release so scrolling/game
            // movement stops immediately; otherwise rate-limit to ~60 Hz.
            if (!moving && was_moving) || (moving && changed && due) {
                last_analog = if moving { (lx, ly, rx, ry) } else { (0.0, 0.0, 0.0, 0.0) };
                last_analog_at = now;
                let _ = proxy.send_event(UserEvent::Gamepad(GamepadEvent::Analog {
                    lx,
                    ly,
                    rx,
                    ry,
                    dt_ms,
                }));
            }
            was_moving = moving;
            std::thread::sleep(Duration::from_millis(8));
        } else {
            was_moving = false;
            last_analog = (0.0, 0.0, 0.0, 0.0);
            std::thread::sleep(Duration::from_millis(400));
        }
    }
}

#[cfg(target_os = "windows")]
struct PlatformBackend;

#[cfg(target_os = "windows")]
impl PlatformBackend {
    fn new() -> Self {
        Self
    }

    fn poll(&mut self) -> GamepadSnapshot {
        use windows::Win32::UI::Input::XboxController::{
            XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_B, XINPUT_GAMEPAD_BACK, XINPUT_GAMEPAD_DPAD_DOWN,
            XINPUT_GAMEPAD_DPAD_LEFT, XINPUT_GAMEPAD_DPAD_RIGHT, XINPUT_GAMEPAD_DPAD_UP,
            XINPUT_GAMEPAD_LEFT_SHOULDER, XINPUT_GAMEPAD_LEFT_THUMB,
            XINPUT_GAMEPAD_RIGHT_SHOULDER, XINPUT_GAMEPAD_RIGHT_THUMB, XINPUT_GAMEPAD_START,
            XINPUT_GAMEPAD_X, XINPUT_GAMEPAD_Y, XINPUT_STATE, XInputGetState,
        };
        for idx in 0..4u32 {
            let mut st = XINPUT_STATE::default();
            let res = unsafe { XInputGetState(idx, &mut st) };
            if res == 0 {
                let gp = st.Gamepad;
                let btns = gp.wButtons;
                let has = |flag: u16| (btns.0 & flag) != 0;
                let norm_i16 = |v: i16| (v as f32 / 32767.0).clamp(-1.0, 1.0);
                return GamepadSnapshot {
                    connected: true,
                    name: format!("Controller {}", idx + 1).into(),
                    lx: norm_i16(gp.sThumbLX),
                    ly: -norm_i16(gp.sThumbLY),
                    rx: norm_i16(gp.sThumbRX),
                    ry: -norm_i16(gp.sThumbRY),
                    lt: (gp.bLeftTrigger as f32) / 255.0,
                    rt: (gp.bRightTrigger as f32) / 255.0,
                    dpad_up: has(XINPUT_GAMEPAD_DPAD_UP.0),
                    dpad_down: has(XINPUT_GAMEPAD_DPAD_DOWN.0),
                    dpad_left: has(XINPUT_GAMEPAD_DPAD_LEFT.0),
                    dpad_right: has(XINPUT_GAMEPAD_DPAD_RIGHT.0),
                    a: has(XINPUT_GAMEPAD_A.0),
                    b: has(XINPUT_GAMEPAD_B.0),
                    x: has(XINPUT_GAMEPAD_X.0),
                    y: has(XINPUT_GAMEPAD_Y.0),
                    lb: has(XINPUT_GAMEPAD_LEFT_SHOULDER.0),
                    rb: has(XINPUT_GAMEPAD_RIGHT_SHOULDER.0),
                    start: has(XINPUT_GAMEPAD_START.0),
                    select: has(XINPUT_GAMEPAD_BACK.0),
                    l3: has(XINPUT_GAMEPAD_LEFT_THUMB.0),
                    r3: has(XINPUT_GAMEPAD_RIGHT_THUMB.0),
                };
            }
        }
        GamepadSnapshot::default()
    }
}

#[cfg(target_os = "linux")]
mod linux_js {
    use super::GamepadSnapshot;
    use std::ffi::CString;
    use std::time::Instant;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct JsEvent {
        time: u32,
        value: i16,
        event_type: u8,
        number: u8,
    }

    const O_RDONLY: i32 = 0;
    const O_NONBLOCK: i32 = 0o4000;
    const JS_EVENT_BUTTON: u8 = 0x01;
    const JS_EVENT_AXIS: u8 = 0x02;
    const JS_EVENT_INIT: u8 = 0x80;

    // <linux/joystick.h> ioctls
    const JSIOCGAXES: u64 = 0x8001_6a11;
    const JSIOCGBUTTONS: u64 = 0x8001_6a12;
    const JSIOCGNAME_64: u64 = 0x8040_6a13;
    const JSIOCGAXMAP: u64 = 0x8040_6a32;
    const JSIOCGBTNMAP: u64 = 0x8400_6a34;

    // Linux ABS / BTN codes
    const ABS_X: u8 = 0x00;
    const ABS_Y: u8 = 0x01;
    const ABS_Z: u8 = 0x02;
    const ABS_RX: u8 = 0x03;
    const ABS_RY: u8 = 0x04;
    const ABS_RZ: u8 = 0x05;
    const ABS_HAT0X: u8 = 0x10;
    const ABS_HAT0Y: u8 = 0x11;

    const BTN_SOUTH: u16 = 0x130;
    const BTN_EAST: u16 = 0x131;
    const BTN_NORTH: u16 = 0x133;
    const BTN_WEST: u16 = 0x134;
    const BTN_TL: u16 = 0x136;
    const BTN_TR: u16 = 0x137;
    const BTN_TL2: u16 = 0x138;
    const BTN_TR2: u16 = 0x139;
    const BTN_SELECT: u16 = 0x13a;
    const BTN_START: u16 = 0x13b;
    const BTN_THUMBL: u16 = 0x13d;
    const BTN_THUMBR: u16 = 0x13e;
    const BTN_DPAD_UP: u16 = 0x220;
    const BTN_DPAD_DOWN: u16 = 0x221;
    const BTN_DPAD_LEFT: u16 = 0x222;
    const BTN_DPAD_RIGHT: u16 = 0x223;

    unsafe extern "C" {
        fn open(pathname: *const std::ffi::c_char, flags: i32, ...) -> i32;
        fn read(fd: i32, buf: *mut std::ffi::c_void, count: usize) -> isize;
        fn close(fd: i32) -> i32;
        fn ioctl(fd: i32, request: u64, ...) -> i32;
        fn __errno_location() -> *mut i32;
    }

    pub struct LinuxBackend {
        fd: i32,
        last_scan: Instant,
        ax_map: [u8; 64],
        ax_count: usize,
        btn_map: [u16; 512],
        btn_count: usize,
        snapshot: GamepadSnapshot,
        axes: [f32; 64],
        buttons: [bool; 512],
    }

    impl Drop for LinuxBackend {
        fn drop(&mut self) {
            if self.fd >= 0 {
                unsafe { close(self.fd) };
            }
        }
    }

    impl LinuxBackend {
        pub fn new() -> Self {
            Self {
                fd: -1,
                last_scan: Instant::now() - std::time::Duration::from_secs(5),
                ax_map: [0; 64],
                ax_count: 0,
                btn_map: [0; 512],
                btn_count: 0,
                snapshot: GamepadSnapshot::default(),
                axes: [0.0; 64],
                buttons: [false; 512],
            }
        }

        fn try_open_device(&mut self) {
            for idx in 0..16 {
                let path = format!("/dev/input/js{idx}");
                let Ok(cpath) = CString::new(path) else { continue };
                let fd = unsafe { open(cpath.as_ptr(), O_RDONLY | O_NONBLOCK) };
                if fd < 0 {
                    continue;
                }
                let mut axes: u8 = 0;
                let mut btns: u8 = 0;
                let mut name_buf = [0u8; 64];
                let mut ax_map = [0u8; 64];
                let mut btn_map = [0u16; 512];
                unsafe {
                    ioctl(fd, JSIOCGAXES, &mut axes as *mut u8);
                    ioctl(fd, JSIOCGBUTTONS, &mut btns as *mut u8);
                    ioctl(fd, JSIOCGNAME_64, name_buf.as_mut_ptr());
                    ioctl(fd, JSIOCGAXMAP, ax_map.as_mut_ptr());
                    ioctl(fd, JSIOCGBTNMAP, btn_map.as_mut_ptr());
                }
                if axes == 0 && btns == 0 {
                    unsafe { close(fd) };
                    continue;
                }
                let end = name_buf.iter().position(|&b| b == 0).unwrap_or(name_buf.len());
                let name = String::from_utf8_lossy(&name_buf[..end]).trim().to_string();
                self.fd = fd;
                self.ax_count = (axes as usize).min(64);
                self.btn_count = (btns as usize).min(512);
                self.ax_map = ax_map;
                self.btn_map = btn_map;
                self.axes = [0.0; 64];
                self.buttons = [false; 512];
                self.snapshot = GamepadSnapshot {
                    connected: true,
                    name: if name.is_empty() {
                        format!("Controller {}", idx + 1)
                    } else {
                        name
                    }
                    .into(),
                    ..Default::default()
                };
                return;
            }
        }

        fn rebuild_snapshot(&mut self) {
            let mut s = GamepadSnapshot {
                connected: self.fd >= 0,
                name: self.snapshot.name.clone(),
                ..Default::default()
            };
            let mut hat_x = 0.0f32;
            let mut hat_y = 0.0f32;
            for i in 0..self.ax_count {
                let code = self.ax_map[i];
                let val = self.axes[i];
                match code {
                    ABS_X => s.lx = val,
                    ABS_Y => s.ly = val,
                    ABS_RX => s.rx = val,
                    ABS_RY => s.ry = val,
                    ABS_Z => s.lt = ((val + 1.0) * 0.5).clamp(0.0, 1.0),
                    ABS_RZ => s.rt = ((val + 1.0) * 0.5).clamp(0.0, 1.0),
                    ABS_HAT0X => hat_x = val,
                    ABS_HAT0Y => hat_y = val,
                    _ => {}
                }
            }
            if hat_x < -0.5 { s.dpad_left = true; }
            if hat_x > 0.5 { s.dpad_right = true; }
            if hat_y < -0.5 { s.dpad_up = true; }
            if hat_y > 0.5 { s.dpad_down = true; }

            for i in 0..self.btn_count {
                if !self.buttons[i] { continue; }
                match self.btn_map[i] {
                    BTN_SOUTH => s.a = true,
                    BTN_EAST => s.b = true,
                    BTN_NORTH => s.y = true,
                    BTN_WEST => s.x = true,
                    BTN_TL => s.lb = true,
                    BTN_TR => s.rb = true,
                    BTN_TL2 => s.lt = 1.0,
                    BTN_TR2 => s.rt = 1.0,
                    BTN_SELECT => s.select = true,
                    BTN_START => s.start = true,
                    BTN_THUMBL => s.l3 = true,
                    BTN_THUMBR => s.r3 = true,
                    BTN_DPAD_UP => s.dpad_up = true,
                    BTN_DPAD_DOWN => s.dpad_down = true,
                    BTN_DPAD_LEFT => s.dpad_left = true,
                    BTN_DPAD_RIGHT => s.dpad_right = true,
                    _ => {}
                }
            }
            self.snapshot = s;
        }

        pub fn poll(&mut self) -> GamepadSnapshot {
            if self.fd < 0 {
                if self.last_scan.elapsed() >= std::time::Duration::from_millis(1400) {
                    self.last_scan = Instant::now();
                    self.try_open_device();
                }
                if self.fd < 0 {
                    return GamepadSnapshot::default();
                }
            }

            let mut ev = JsEvent::default();
            let ev_size = std::mem::size_of::<JsEvent>();
            let mut updated = false;
            loop {
                let n = unsafe { read(self.fd, (&mut ev as *mut JsEvent).cast(), ev_size) };
                if n == ev_size as isize {
                    let kind = ev.event_type & !JS_EVENT_INIT;
                    let idx = ev.number as usize;
                    if kind == JS_EVENT_BUTTON && idx < self.buttons.len() {
                        self.buttons[idx] = ev.value != 0;
                        updated = true;
                    } else if kind == JS_EVENT_AXIS && idx < self.axes.len() {
                        self.axes[idx] = (ev.value as f32 / 32767.0).clamp(-1.0, 1.0);
                        updated = true;
                    }
                } else {
                    if n < 0 {
                        let err = unsafe { *__errno_location() };
                        if err != 11 && err != 4 {
                            // Disconnected (ENODEV / EIO / etc.)
                            unsafe { close(self.fd) };
                            self.fd = -1;
                            self.snapshot = GamepadSnapshot::default();
                            return self.snapshot.clone();
                        }
                    }
                    break;
                }
            }
            if updated {
                self.rebuild_snapshot();
            }
            self.snapshot.clone()
        }
    }
}

#[cfg(target_os = "linux")]
type PlatformBackend = linux_js::LinuxBackend;

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
struct PlatformBackend;

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
impl PlatformBackend {
    fn new() -> Self { Self }
    fn poll(&mut self) -> GamepadSnapshot { GamepadSnapshot::default() }
}

#[cfg(test)]
mod tests {
    use super::{apply_deadzone, apply_radial_deadzone};

    #[test]
    fn deadzone_zeros_small_deflection_and_scales_range() {
        assert_eq!(apply_deadzone(0.10, 0.18), 0.0);
        assert_eq!(apply_deadzone(-0.18, 0.18), 0.0);
        assert!((apply_deadzone(1.0, 0.18) - 1.0).abs() < 1e-4);
        assert!((apply_deadzone(-1.0, 0.18) + 1.0).abs() < 1e-4);
        let mid = apply_deadzone(0.59, 0.18);
        assert!(mid > 0.49 && mid < 0.51);
    }

    #[test]
    fn radial_deadzone_preserves_diagonal_angle() {
        assert_eq!(apply_radial_deadzone(0.10, 0.10, 0.16), (0.0, 0.0));
        // Diagonal beyond deadzone keeps both components proportional (x == y)
        let (rx, ry) = apply_radial_deadzone(0.60, 0.12, 0.16);
        assert!(rx > 0.0 && ry > 0.0);
        assert!(((ry / rx) - 0.2).abs() < 1e-4);
    }
}
