use crate::{
    dock::Dock,
    drawing::Mark,
    library::Library,
    settings::{Settings, SOUNDS},
};
use std::{
    cell::Cell,
    io,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use tiny_skia::{PixmapMut, Point};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::GetDpiForWindow, Shell::*, WindowsAndMessaging::*},
};
pub const TRAY: u32 = WM_APP + 1;
pub const TOGGLE: u32 = WM_APP + 2;
pub const DISPLAYS: u32 = WM_APP + 3;
pub const QUIT: u32 = WM_APP + 4;
pub const RESTORE_TRAY: u32 = WM_APP + 5;
pub const LOST_CAPTURE: u32 = WM_APP + 6;
pub const TRAY_EVENT: u32 = WM_APP + 7;
pub const CONTROL: &str = "TinyHand.Windows.Controller.v1";
const OVERLAY: &str = "TinyHand.Windows.Overlay.v1";
thread_local! {
    pub static ARROW: Cell<bool> = const {Cell::new(false)};
    static SHELL_READY: Cell<u32> = const {Cell::new(0)};
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub unsafe fn cursor() -> POINT {
    let mut pt = zeroed();
    GetCursorPos(&mut pt);
    pt
}
pub unsafe fn pointer(arrow: bool) {
    SetCursor(if arrow {
        LoadCursorW(null_mut(), IDC_ARROW)
    } else {
        null_mut()
    });
}
pub unsafe fn error(s: &str) {
    MessageBoxW(
        null_mut(),
        wide(s).as_ptr(),
        wide("TinyHand for Windows").as_ptr(),
        MB_OK | MB_ICONERROR,
    );
}
unsafe extern "system" fn control_proc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        TRAY => {
            PostMessageW(hwnd, TRAY_EVENT, w, l);
            0
        }
        WM_CLOSE => {
            PostMessageW(hwnd, QUIT, 0, 0);
            0
        }
        WM_DISPLAYCHANGE => {
            PostMessageW(hwnd, DISPLAYS, 0, 0);
            0
        }
        m if m != 0 && m == SHELL_READY.get() => {
            PostMessageW(hwnd, RESTORE_TRAY, 0, 0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}
unsafe extern "system" fn overlay_proc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_SETCURSOR => {
            pointer(ARROW.get());
            1
        }
        WM_ERASEBKGND => 1,
        WM_CAPTURECHANGED => {
            PostMessageW(hwnd, LOST_CAPTURE, 0, 0);
            0
        }
        WM_CLOSE => {
            PostMessageW(hwnd, QUIT, 0, 0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}
pub unsafe fn classes() -> io::Result<()> {
    SHELL_READY.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
    for (name, proc) in [
        (
            CONTROL,
            control_proc as unsafe extern "system" fn(_, _, _, _) -> _,
        ),
        (OVERLAY, overlay_proc),
    ] {
        let class = wide(name);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}
pub unsafe fn control_window() -> io::Result<HWND> {
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        wide(CONTROL).as_ptr(),
        wide("TinyHand").as_ptr(),
        WS_POPUP,
        0,
        0,
        0,
        0,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    if hwnd.is_null() {
        Err(io::Error::last_os_error())
    } else {
        Ok(hwnd)
    }
}
pub unsafe fn notify(hwnd: HWND, operation: u32) -> bool {
    let mut data: NOTIFYICONDATAW = zeroed();
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = 1;
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = TRAY;
    data.hIcon = LoadIconW(GetModuleHandleW(null()), 1usize as *const u16);
    let tip = wide("TinyHand · Toggle pointer (Ctrl+Alt+H) · Right-click for settings");
    data.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(operation, &data) != 0
}
pub unsafe fn monitors() -> io::Result<Vec<RECT>> {
    unsafe extern "system" fn collect(_: HMONITOR, _: HDC, r: *mut RECT, param: LPARAM) -> i32 {
        (*(param as *mut Vec<RECT>)).push(*r);
        1
    }
    let mut list = Vec::new();
    if EnumDisplayMonitors(
        null_mut(),
        null(),
        Some(collect),
        &mut list as *mut _ as isize,
    ) == 0
        || list.is_empty()
    {
        Err(io::Error::last_os_error())
    } else {
        Ok(list)
    }
}

pub struct Screen {
    lens: Option<Lens>,
    request: Option<tiny_skia::IntRect>,
    pub hwnd: HWND,
    pub rect: RECT,
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    pub marks: Vec<Mark>,
    pub dirty: bool,
    pub grip: f32,
    pub last: Option<Point>,
    pub dock_open: bool,
}
impl Screen {
    pub fn w(&self) -> i32 {
        self.rect.right - self.rect.left
    }
    pub fn h(&self) -> i32 {
        self.rect.bottom - self.rect.top
    }
    pub fn contains(&self, pt: POINT) -> bool {
        pt.x >= self.rect.left
            && pt.x < self.rect.right
            && pt.y >= self.rect.top
            && pt.y < self.rect.bottom
    }
    pub fn local(&self, pt: POINT) -> Point {
        Point::from_xy(
            (pt.x - self.rect.left) as f32,
            (pt.y - self.rect.top) as f32,
        )
    }
    pub fn dock(&self) -> Dock {
        Dock::new(
            self.w() as f32,
            self.h() as f32,
            unsafe { GetDpiForWindow(self.hwnd).max(96) as f32 } / 96.,
        )
    }
    pub unsafe fn new(rect: RECT) -> io::Result<Self> {
        let mut s = Self {
            lens: None,
            request: None,
            hwnd: null_mut(),
            rect,
            dc: null_mut(),
            bmp: null_mut(),
            old: null_mut(),
            bits: null_mut(),
            marks: vec![],
            dirty: true,
            grip: 0.,
            last: None,
            dock_open: false,
        };
        s.hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            wide(OVERLAY).as_ptr(),
            wide("TinyHand pointer").as_ptr(),
            WS_POPUP,
            rect.left,
            rect.top,
            s.w(),
            s.h(),
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if s.hwnd.is_null() {
            return Err(io::Error::last_os_error());
        }
        s.dc = CreateCompatibleDC(null_mut());
        if s.dc.is_null() {
            return Err(io::Error::last_os_error());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: s.w(),
                biHeight: -s.h(),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..zeroed()
            },
            ..zeroed()
        };
        let mut data = null_mut();
        s.bmp = CreateDIBSection(s.dc, &info, DIB_RGB_COLORS, &mut data, null_mut(), 0);
        if s.bmp.is_null() {
            return Err(io::Error::last_os_error());
        }
        s.bits = data.cast();
        s.old = SelectObject(s.dc, s.bmp);
        Ok(s)
    }
    pub fn canvas(&mut self) -> PixmapMut<'_> {
        let (w, h) = (self.w() as u32, self.h() as u32);
        let data =
            unsafe { std::slice::from_raw_parts_mut(self.bits, w as usize * h as usize * 4) };
        PixmapMut::from_bytes(data, w, h).unwrap()
    }
    pub unsafe fn present(&mut self, region: Option<tiny_skia::IntRect>) -> io::Result<()> {
        let dst = POINT {
            x: self.rect.left,
            y: self.rect.top,
        };
        let size = SIZE {
            cx: self.w(),
            cy: self.h(),
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let dirty = region.map(|r| RECT {
            left: r.left(),
            top: r.top(),
            right: r.right(),
            bottom: r.bottom(),
        });
        let src = POINT { x: 0, y: 0 };
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            pptDst: &dst,
            psize: &size,
            hdcSrc: self.dc,
            pptSrc: &src,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: dirty.as_ref().map_or(null(), std::ptr::from_ref),
            ..zeroed()
        };
        if UpdateLayeredWindowIndirect(self.hwnd, &info) == 0 {
            Err(io::Error::last_os_error())
        } else {
            self.request_background();
            Ok(())
        }
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        unsafe {
            if !self.old.is_null() {
                SelectObject(self.dc, self.old);
            }
            if !self.bmp.is_null() {
                DeleteObject(self.bmp);
            }
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
            if !self.hwnd.is_null() {
                DestroyWindow(self.hwnd);
            }
        }
    }
}

// Read only the rectangle used by the water lens. The desktop DC includes
// layered windows, including our previous frame. Undo its premultiplied
// source-over blend before uploading any pixels to the shader.
fn recover_background(pixel: &mut [u8], overlay: &[u8]) {
    let through = 255 - overlay[3] as i32;
    if through < 32 {
        pixel.fill(0);
        return;
    }
    for c in 0..3 {
        let delta = pixel[c] as i32 - overlay[c] as i32;
        // A stale frame or occluding window can make inversion impossible.
        if delta < -5 || delta > through + 5 {
            pixel.fill(0);
            return;
        }
        pixel[c] = ((delta * 255 + through / 2) / through).clamp(0, 255) as u8;
    }
    pixel[3] = 255;
}

fn read_patch(left: i32, top: i32, w: i32, h: i32, pixels: &mut [u8]) -> bool {
    unsafe {
        let dc = GetDC(null_mut());
        if dc.is_null() {
            return false;
        }
        let mem = CreateCompatibleDC(dc);
        let bmp = CreateCompatibleBitmap(dc, w, h);
        let mut ok = false;
        if !mem.is_null() && !bmp.is_null() {
            let old = SelectObject(mem, bmp);
            let copied = BitBlt(mem, 0, 0, w, h, dc, left, top, SRCCOPY);
            SelectObject(mem, old);
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..zeroed()
                },
                ..zeroed()
            };
            ok = copied != 0
                && GetDIBits(
                    mem,
                    bmp,
                    0,
                    h as u32,
                    pixels.as_mut_ptr().cast(),
                    &mut info,
                    DIB_RGB_COLORS,
                ) == h;
        }
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !mem.is_null() {
            DeleteDC(mem);
        }
        ReleaseDC(null_mut(), dc);
        ok
    }
}

// Only one read may be in flight. Never queue stale desktop images or
// block pointer input waiting for the Windows compositor.
struct Patch {
    area: tiny_skia::IntRect,
    pixels: Vec<u8>,
    time: std::time::Instant,
}

struct Lens {
    requests: std::sync::mpsc::SyncSender<Patch>,
    results: std::sync::mpsc::Receiver<Option<Patch>>,
    latest: Option<Patch>,
    busy: bool,
}
impl Lens {
    fn new(left: i32, top: i32) -> Option<Self> {
        let (requests, work) = std::sync::mpsc::sync_channel::<Patch>(1);
        let (done, results) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("Water lens".into())
            .spawn(move || {
                while let Ok(mut patch) = work.recv() {
                    let area = patch.area;
                    let mut desktop = vec![0; patch.pixels.len()];
                    let ok = read_patch(
                        left + area.x(),
                        top + area.y(),
                        area.width() as i32,
                        area.height() as i32,
                        &mut desktop,
                    );
                    if ok {
                        for (px, over) in desktop
                            .chunks_exact_mut(4)
                            .zip(patch.pixels.chunks_exact(4))
                        {
                            recover_background(px, over);
                        }
                        patch.pixels = desktop;
                    }
                    if done.send(ok.then_some(patch)).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            requests,
            results,
            latest: None,
            busy: false,
        })
    }

    fn sample(&mut self, area: tiny_skia::IntRect, pixels: &mut [u8]) -> bool {
        if let Ok(result) = self.results.try_recv() {
            self.busy = false;
            self.latest = result;
        }
        let Some(patch) = &self.latest else {
            return false;
        };
        if patch.time.elapsed().as_millis() > 90 {
            self.latest = None;
            return false;
        }
        let Some(common) = patch.area.intersect(&area) else {
            return false;
        };
        // Keep the sample anchored in screen coordinates as the hand moves.
        pixels.fill(0);
        let width = common.width() as usize * 4;
        for y in common.top()..common.bottom() {
            let offset = |r: tiny_skia::IntRect| {
                ((y - r.top()) as usize * r.width() as usize + (common.left() - r.left()) as usize)
                    * 4
            };
            let src = offset(patch.area);
            let dst = offset(area);
            pixels[dst..dst + width].copy_from_slice(&patch.pixels[src..src + width]);
        }
        true
    }
}

impl Screen {
    fn request_background(&mut self) {
        let Some(area) = self.request.take() else {
            self.lens = None;
            return;
        };
        if self.lens.is_none() {
            self.lens = Lens::new(self.rect.left, self.rect.top);
        }
        if self.lens.as_ref().is_none_or(|lens| lens.busy) {
            return;
        }
        let Some(image) = self.canvas().as_ref().clone_rect(area) else {
            return;
        };
        let lens = self.lens.as_mut().unwrap();
        lens.busy = lens
            .requests
            .try_send(Patch {
                area,
                pixels: image.take(),
                time: std::time::Instant::now(),
            })
            .is_ok();
    }
}

impl crate::water::Background for Screen {
    fn size(&self) -> (u32, u32) {
        (self.w() as u32, self.h() as u32)
    }
    fn read(&mut self, area: tiny_skia::IntRect, pixels: &mut [u8]) -> bool {
        if area.left() < 0
            || area.top() < 0
            || area.right() > self.w()
            || area.bottom() > self.h()
            || pixels.len() != area.width() as usize * area.height() as usize * 4
        {
            return false;
        }
        self.request = Some(area);
        self.lens
            .as_mut()
            .is_some_and(|lens| lens.sample(area, pixels))
    }
}

#[test]
fn undo_overlay_without_feedback() {
    let mut px = [65, 135, 185, 0];
    recover_background(&mut px, &[40, 85, 110, 191]);
    assert_eq!(px, [0, 0, 0, 0]); // exceeds the available direct transmission
    let mut px = [65, 135, 170, 0];
    recover_background(&mut px, &[40, 85, 110, 191]);
    assert_eq!(px, [100, 199, 239, 255]);
    recover_background(&mut px, &[100, 199, 239, 255]);
    assert_eq!(px, [0; 4]); // opaque stick or toolbar
}

pub unsafe fn choose_png(hwnd: HWND) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut buf = vec![0u16; 32768];
    let filter = wide("Transparent PNG\0*.png\0");
    let title = wide("Import an upward-pointing hand on a transparent background");
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: buf.as_mut_ptr(),
        nMaxFile: buf.len() as u32,
        lpstrTitle: title.as_ptr(),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..zeroed()
    };
    if GetOpenFileNameW(&mut dialog) == 0 {
        return None;
    }
    Some(std::ffi::OsString::from_wide(&buf[..buf.iter().position(|v| *v == 0)?]).into())
}
pub unsafe fn menu(hwnd: HWND, pt: POINT, s: &Settings, active: bool, library: &Library) -> usize {
    unsafe fn item(m: HMENU, id: usize, title: &str, checked: bool) {
        AppendMenuW(
            m,
            if checked { MF_CHECKED } else { MF_STRING },
            id,
            wide(title).as_ptr(),
        );
    }
    unsafe fn sub(m: HMENU, child: HMENU, title: &str) {
        AppendMenuW(m, MF_POPUP, child as usize, wide(title).as_ptr());
    }
    let menu = CreatePopupMenu();
    let styles = CreatePopupMenu();
    for i in 0..library.thumbs.len() {
        item(
            styles,
            1000 + i,
            &library.title(i).replace('&', "&&"),
            i == s.style,
        );
    }
    let sounds = CreatePopupMenu();
    for (i, (name, _)) in SOUNDS.iter().enumerate() {
        item(
            sounds,
            200 + i,
            &format!("{}{}", name[..1].to_uppercase(), &name[1..]),
            i == s.sound,
        );
    }
    let sizes = CreatePopupMenu();
    for (i, name) in ["Small", "Medium", "Large"].iter().enumerate() {
        item(sizes, 300 + i, name, i == s.size);
    }
    item(
        menu,
        1,
        if active {
            "Hide pointer\tEsc"
        } else {
            "Show pointer\tCtrl+Alt+H"
        },
        false,
    );
    sub(menu, styles, "Pointer style");
    sub(menu, sizes, "Pointer size");
    let pins = CreatePopupMenu();
    for (i, pinned) in s.pins.iter().enumerate() {
        item(
            pins,
            400 + i,
            &format!("{} · {}", i + 1, library.title(*pinned).replace('&', "&&")),
            *pinned == s.style,
        );
    }
    sub(menu, pins, "Pin current pointer to toolbar slot");
    item(menu, 5, "Import hand from PNG…", false);
    sub(menu, sounds, "Tap sound");
    item(menu, 2, "Play tap sounds", s.audible);
    item(menu, 3, "Clear drawing\tCtrl+Alt+X", false);
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    item(menu, 6, "About TinyHand…", false);
    item(menu, 4, "Quit TinyHand", false);
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        pt.x,
        pt.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(menu);
    PostMessageW(hwnd, WM_NULL, 0, 0);
    cmd as usize
}
