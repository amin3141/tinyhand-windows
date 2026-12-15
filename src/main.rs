#![windows_subsystem = "windows"]

mod animation;
mod art;
mod audio;
mod dock;
mod drawing;
mod gpu;
mod lava;
mod library;
mod monster;
mod native;
mod settings;
#[cfg(test)]
mod tests;
mod water;

use art::{Sprite, LASER};
use audio::Audio;
use drawing::Mark;
use library::Library;
use native::*;
use settings::{Settings, SIZES};
use std::{
    io,
    mem::zeroed,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::ClientToScreen,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

struct App {
    owner: HWND,
    screens: Vec<Screen>,
    active: bool,
    held: bool,
    drawing: Option<usize>,
    prefs: Settings,
    sprite: Option<Sprite>,
    library: Library,
    gallery: Option<usize>,
    audio: Audio,
    press: f32,
    last_frame: Instant,
    reveal_until: Instant,
    prior: HWND,
    quitting: bool,
}
impl App {
    unsafe fn new(owner: HWND) -> Self {
        let library = Library::load();
        let mut prefs = Settings::load();
        if prefs.style >= library.thumbs.len() {
            prefs.style = 0;
        }
        for (i, pin) in prefs.pins.iter_mut().enumerate() {
            if *pin >= library.thumbs.len() {
                *pin = i;
            }
        }
        let sprite = library.get(prefs.style).map(Sprite::load);
        Self {
            owner,
            screens: vec![],
            active: false,
            held: false,
            drawing: None,
            prefs,
            sprite,
            library,
            gallery: None,
            audio: Audio::new(),
            press: 0.,
            last_frame: Instant::now(),
            reveal_until: Instant::now(),
            prior: null_mut(),
            quitting: false,
        }
    }
    unsafe fn show(&mut self) -> io::Result<()> {
        if self.active {
            return Ok(());
        }
        if self.prefs.audible {
            self.audio.warm();
        }
        self.prior = GetForegroundWindow();
        self.screens = monitors()?
            .into_iter()
            .map(|r| Screen::new(r))
            .collect::<io::Result<_>>()?;
        self.reveal_until = Instant::now() + Duration::from_secs(3);
        self.active = true;
        let pt = cursor();
        self.frame(pt, Instant::now())?;
        for s in &self.screens {
            ShowWindow(s.hwnd, SW_SHOWNOACTIVATE);
        }
        if let Some(s) = self.screens.iter().find(|s| s.contains(pt)) {
            SetForegroundWindow(s.hwnd);
        }
        SetTimer(self.owner, 1, 16, None);
        RegisterHotKey(self.owner, 2, MOD_NOREPEAT, VK_ESCAPE as u32);
        RegisterHotKey(
            self.owner,
            3,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            'X' as u32,
        );
        Ok(())
    }
    unsafe fn hide(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        KillTimer(self.owner, 1);
        UnregisterHotKey(self.owner, 2);
        UnregisterHotKey(self.owner, 3);
        self.end();
        let foreground = GetForegroundWindow();
        let restore = self.screens.iter().any(|s| s.hwnd == foreground) || foreground == self.owner;
        self.screens.clear();
        self.gallery = None;
        self.press = 0.;
        ARROW.set(true);
        pointer(true);
        if restore && !self.prior.is_null() && IsWindow(self.prior) != 0 {
            SetForegroundWindow(self.prior);
        }
    }
    unsafe fn toggle(&mut self) -> io::Result<()> {
        if self.active {
            self.hide();
            Ok(())
        } else {
            self.show()
        }
    }
    fn dirty(&mut self) {
        for s in &mut self.screens {
            s.dirty = true;
        }
    }
    fn clear(&mut self) {
        self.drawing = None;
        for s in &mut self.screens {
            s.marks.clear();
            s.dirty = true;
        }
    }
    fn style(&mut self, i: usize) {
        self.prefs.style = i;
        self.sprite = self.library.get(i).map(Sprite::load);
        self.dirty();
    }
    fn play(&self) {
        if self.prefs.audible {
            self.audio.tap(self.prefs.sound);
        }
    }
    unsafe fn command(&mut self, id: usize) -> io::Result<()> {
        match id {
            1 => return self.toggle(),
            2 => self.prefs.audible = !self.prefs.audible,
            3 => {
                self.clear();
                return Ok(());
            }
            4 => {
                self.quitting = true;
                return Ok(());
            }
            5 => {
                let active = self.active;
                if active {
                    self.hide();
                }
                if let Some(path) = choose_png(self.owner) {
                    match self.library.import(&path) {
                        Ok(i) => self.style(i),
                        Err(e) => error(&e.to_string()),
                    }
                }
                if active {
                    self.show()?;
                }
            }
            6 => {
                let text=format!("TinyHand for Windows {}\n\nCtrl+Alt+H toggles the pointer. Click to tap, drag to draw, or hold Ctrl while drawing an arrow. Esc returns to the desktop.\n\nOriginal TinyHand and assets by Kamran Ahmed. Windows port by amin3141.\n\n{}",env!("CARGO_PKG_VERSION"),include_str!("../LICENSE"));
                MessageBoxW(
                    self.screens.first().map_or(self.owner, |s| s.hwnd),
                    wide(&text).as_ptr(),
                    wide("About TinyHand").as_ptr(),
                    MB_OK,
                );
                return Ok(());
            }
            n if n >= 1000 && n - 1000 < self.library.thumbs.len() => self.style(id - 1000),
            400..=404 => {
                let slot = id - 400;
                if let Some(old) = self.prefs.pins.iter().position(|i| *i == self.prefs.style) {
                    self.prefs.pins.swap(slot, old);
                }
                self.prefs.pins[slot] = self.prefs.style;
            }
            200..=214 => {
                self.prefs.sound = id - 200;
                self.audio.tap(self.prefs.sound);
            }
            300..=302 => self.prefs.size = id - 300,
            _ => return Ok(()),
        }
        self.prefs.save();
        self.dirty();
        Ok(())
    }
    unsafe fn popup(&mut self, pt: POINT) -> io::Result<()> {
        self.end();
        ARROW.set(true);
        pointer(true);
        let target = self
            .screens
            .iter()
            .find(|s| s.contains(pt))
            .map_or(self.owner, |s| s.hwnd);
        let id = menu(target, pt, &self.prefs, self.active, &self.library);
        self.dirty();
        self.command(id)
    }
    fn mark_at(&self, point: tiny_skia::Point) -> Mark {
        let hand = self.library.get(self.prefs.style);
        if hand.is_some_and(|h| h.id == "water") {
            Mark::water(point, Instant::now())
        } else {
            Mark::new(point, hand.map_or(0xff291f, |h| h.ink))
        }
    }
    unsafe fn down(&mut self, pt: POINT) -> io::Result<()> {
        let Some(i) = self.screens.iter().position(|s| s.contains(pt)) else {
            return Ok(());
        };
        let s = &self.screens[i];
        let local = s.local(pt);
        if let Some(page) = self.gallery {
            if let Some(idx) = s.dock().gallery_hit(local, page, self.library.thumbs.len()) {
                self.gallery = None;
                return self.command(1000 + idx);
            }
        }
        if s.dock_open {
            if let Some(slot) = s.dock().hit(local) {
                return match slot {
                    dock::HIDE => self.command(1),
                    dock::SOUND => self.command(2),
                    dock::MORE => {
                        self.gallery = if self.gallery.is_some() {
                            None
                        } else {
                            Some(self.prefs.style / 40)
                        };
                        self.dirty();
                        Ok(())
                    }
                    5 => self.command(1000 + LASER),
                    _ => self.command(1000 + self.prefs.pins[slot]),
                };
            }
        }
        let hwnd = s.hwnd;
        if self.gallery.take().is_some() {
            self.dirty();
            return Ok(());
        }
        self.end();
        self.held = true;
        self.press = 1.;
        if let Some(animation) = self
            .sprite
            .as_mut()
            .and_then(|sprite| sprite.animation.as_mut())
        {
            animation.tap(Instant::now(), local);
        }
        SetCapture(hwnd);
        let mark = self.mark_at(local);
        self.screens[i].marks.push(mark);
        self.screens[i].dirty = true;
        self.drawing = Some(i);
        self.play();
        Ok(())
    }
    fn drag(&mut self, pt: POINT) {
        if !self.held {
            return;
        }
        let Some(i) = self.screens.iter().position(|s| s.contains(pt)) else {
            return;
        };
        let local = self.screens[i].local(pt);
        if self.drawing != Some(i) {
            self.finish_mark();
            let mark = self.mark_at(local);
            self.screens[i].marks.push(mark);
            self.drawing = Some(i);
        }
        if let Some(mark) = self.screens[i].marks.last_mut() {
            mark.extend(local);
            mark.arrow = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
            self.screens[i].dirty = true;
        }
    }
    fn finish_mark(&mut self) {
        if let Some(i) = self.drawing.take() {
            if let Some(mark) = self.screens[i].marks.last_mut() {
                mark.ended = Some(Instant::now());
            }
        }
    }
    unsafe fn end(&mut self) {
        self.finish_mark();
        if self.held {
            self.held = false;
            if let Some(animation) = self.sprite.as_mut().and_then(|s| s.animation.as_mut()) {
                animation.release(Instant::now());
            }
            ReleaseCapture();
            self.dirty();
        }
    }
    unsafe fn frame(&mut self, pt: POINT, now: Instant) -> io::Result<()> {
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        let was_pressed = self.press > 0.;
        if !self.held {
            self.press *= 0.82f32.powf(dt * 60.);
            if self.press < 0.002 {
                self.press = 0.;
            }
        }
        let style = self.prefs.style;
        // The global cursor can be ahead of the queued mouse messages. Draw
        // the pointer and the end of the stroke from the same input sample.
        let ink_tip = self
            .drawing
            .and_then(|i| self.screens[i].marks.last().map(|m| (i, m.tip())));
        for (index, s) in self.screens.iter_mut().enumerate() {
            let (active, local) = match ink_tip {
                Some((i, tip)) if i == index => (true, tip),
                _ => (ink_tip.is_none() && s.contains(pt), s.local(pt)),
            };
            let dock = s.dock();
            let show_dock = active
                && !self.held
                && (now < self.reveal_until || self.gallery.is_some() || dock.near(local));
            let hover = if show_dock { dock.hit(local) } else { None };
            let ui = hover.is_some() || self.gallery.is_some();
            let gallery_hover = self
                .gallery
                .and_then(|page| dock.gallery_hit(local, page, self.library.thumbs.len()));
            let target = if active { Some(local) } else { None };
            let goal =
                (local.x + s.w() as f32 * 0.3).clamp(s.w() as f32 * 0.15, s.w() as f32 * 1.05);
            let settling = active && (goal - s.grip).abs() > 0.3;
            if s.last.is_none() || !settling {
                s.grip = goal;
            } else {
                s.grip += (goal - s.grip) * (1. - 0.92f32.powf(dt * 60.));
            }
            let mut ink_changed = false;
            s.marks.retain(|m| {
                let a = m.alpha(now);
                ink_changed |= a < 1. || m.animating(now);
                a > 0.
            });
            let redraw = s.dirty
                || ink_changed
                || s.last != target
                || s.dock_open != show_dock
                || settling
                || (active && was_pressed && !self.held);
            let lean = (goal - s.grip) / (s.w() as f32 * 0.22);
            let placement = self
                .sprite
                .as_ref()
                .filter(|_| active && !ui)
                .map(|sprite| {
                    sprite.placement(
                        s.h() as f32,
                        self.library.get(style).unwrap(),
                        local,
                        s.grip,
                        self.press,
                        SIZES[self.prefs.size],
                    )
                });
            let animated =
                self.sprite
                    .as_mut()
                    .zip(placement.as_ref())
                    .is_some_and(|(sprite, pose)| {
                        sprite.advance(now, lean, redraw || show_dock, pose, Some(s))
                    });
            if !redraw && !animated {
                continue;
            }
            if !redraw && !show_dock {
                let region = self
                    .sprite
                    .as_mut()
                    .and_then(|sprite| sprite.animation.as_mut())
                    .and_then(|animation| animation.refresh(&mut s.canvas()));
                if let Some(region) = region {
                    s.present(Some(region))?;
                    continue;
                }
            }
            s.dirty = false;
            s.last = target;
            s.dock_open = show_dock;
            let height = s.h() as f32;
            let marks = std::mem::take(&mut s.marks);
            {
                let mut canvas = s.canvas();
                // Alpha 1 lets Windows route clicks on empty presentation space
                // to this window. Hiding the overlay restores ordinary input.
                canvas.fill(art::color(0, 1));
                for m in &marks {
                    m.draw(&mut canvas, now);
                }
                if active {
                    ARROW.set(ui);
                    pointer(ui);
                    if !ui {
                        let size = SIZES[self.prefs.size];
                        if let Some((sprite, pose)) = self.sprite.as_mut().zip(placement) {
                            sprite.draw_placed(&mut canvas, self.library.get(style).unwrap(), pose);
                        } else {
                            art::laser(
                                &mut canvas,
                                local,
                                (height * 0.0038 * size / 0.13).max(4.) * (1. + 0.2 * self.press),
                            );
                        }
                    }
                    if show_dock {
                        dock.draw(
                            &mut canvas,
                            &self.library.thumbs,
                            &self.prefs.pins,
                            style,
                            self.prefs.audible,
                            hover,
                        );
                        if let Some(page) = self.gallery {
                            dock.gallery(
                                &mut canvas,
                                &self.library.thumbs,
                                page,
                                style,
                                gallery_hover,
                            );
                        }
                    }
                }
            }
            s.marks = marks;
            s.present(None)?;
        }
        Ok(())
    }
    unsafe fn event(&mut self, msg: &MSG) -> io::Result<bool> {
        let pt = || {
            let mut p = POINT {
                x: (msg.lParam as u16 as i16) as i32,
                y: ((msg.lParam >> 16) as u16 as i16) as i32,
            };
            ClientToScreen(msg.hwnd, &mut p);
            p
        };
        match msg.message {
            QUIT => self.quitting = true,
            TOGGLE => self.toggle()?,
            RESTORE_TRAY => {
                notify(self.owner, NIM_ADD);
            }
            TRAY_EVENT => match msg.lParam as u32 {
                WM_LBUTTONUP => self.toggle()?,
                WM_RBUTTONUP | WM_CONTEXTMENU => self.popup(cursor())?,
                _ => (),
            },
            DISPLAYS if self.active => {
                self.hide();
                self.show()?;
            }
            WM_HOTKEY => match msg.wParam {
                1 => self.toggle()?,
                2 => self.hide(),
                3 => self.clear(),
                _ => (),
            },
            WM_KEYDOWN if self.active && msg.wParam == VK_ESCAPE as usize => self.hide(),
            WM_TIMER if self.active => self.frame(cursor(), Instant::now())?,
            WM_LBUTTONDOWN if self.active => {
                self.down(pt())?;
                if self.active {
                    self.frame(cursor(), Instant::now())?;
                }
            }
            WM_MOUSEMOVE if self.active => self.drag(pt()),
            WM_MOUSEWHEEL if self.gallery.is_some() => {
                let pages = self.library.thumbs.len().div_ceil(40);
                let page = self.gallery.unwrap();
                self.gallery = Some(if (msg.wParam >> 16) as i16 > 0 {
                    (page + pages - 1) % pages
                } else {
                    (page + 1) % pages
                });
                self.dirty();
            }
            WM_LBUTTONUP if self.held => {
                self.drag(pt());
                self.end();
            }
            LOST_CAPTURE if self.held && GetCapture().is_null() => self.end(),
            WM_RBUTTONUP if self.active => self.popup(pt())?,
            _ => return Ok(false),
        }
        Ok(true)
    }
}
impl Drop for App {
    fn drop(&mut self) {
        unsafe {
            self.hide();
            UnregisterHotKey(self.owner, 1);
            notify(self.owner, NIM_DELETE);
            DestroyWindow(self.owner);
        }
    }
}
unsafe fn run() -> io::Result<()> {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let existing = FindWindowW(wide(CONTROL).as_ptr(), null());
    if !existing.is_null() {
        PostMessageW(existing, TOGGLE, 0, 0);
        return Ok(());
    }
    classes()?;
    let owner = control_window()?;
    let mut app = App::new(owner);
    let tray = notify(owner, NIM_ADD);
    let hotkey = RegisterHotKey(owner, 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'H' as u32) != 0;
    if !hotkey && !tray {
        return Err(io::Error::other(
            "Windows could not register the tray icon or the toggle shortcut.",
        ));
    }
    app.show()?;
    let mut msg: MSG = zeroed();
    while !app.quitting {
        match GetMessageW(&mut msg, null_mut(), 0, 0) {
            -1 => return Err(io::Error::last_os_error()),
            0 => break,
            _ => (),
        }
        if !app.event(&msg)? {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
fn main() {
    unsafe {
        if let Err(e) = run() {
            error(&format!(
                "TinyHand could not start or update its overlay.\n\n{e}"
            ));
            std::process::exit(1);
        }
    }
}
