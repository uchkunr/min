use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tao::event_loop::EventLoopProxy;
use tao::window::Window;

use crate::platform::AppEvent;

#[cfg(windows)]
const BAR_HEIGHT_LOGICAL: f64 = 2.0;

#[cfg(windows)]
const AMBER_COLORREF: u32 = 0x000B_9EF5; // #f59e0b in 0x00BBGGRR

/// Thin 2px top progress line (#f59e0b) owned by the main window.
/// Uses an owned WS_POPUP tool window so it always composites cleanly above
/// WebView2's DirectComposition (D3D11) surface with zero extra RAM and 0ms latency.
pub struct ProgressBar {
    #[cfg(windows)]
    hwnd: isize,
    progress: f32,
    visible: bool,
    finishing: bool,
    finish_hold: u8,
    ticking: Arc<AtomicBool>,
}

impl ProgressBar {
    #[cfg(windows)]
    pub fn new(window: &Window) -> Self {
        use tao::platform::windows::WindowExtWindows;
        use windows::core::{w, PCWSTR};
        use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
        use windows::Win32::Graphics::Gdi::CreateSolidBrush;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, RegisterClassW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, SetLayeredWindowAttributes, LWA_ALPHA,
            WNDCLASSW, WS_POPUP,
        };

        unsafe extern "system" fn wnd_proc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }

        let owner = HWND(window.hwnd() as *mut _);
        let class_name = w!("MinProgressLine");

        unsafe {
            let brush = CreateSolidBrush(COLORREF(AMBER_COLORREF));
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                lpszClassName: class_name,
                hbrBackground: brush,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED,
                class_name,
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                0,
                2,
                Some(owner),
                None,
                None,
                None,
            );

            let raw = if let Ok(h) = hwnd {
                let _ = SetLayeredWindowAttributes(h, COLORREF(0), 240, LWA_ALPHA);
                h.0 as isize
            } else {
                0
            };

            Self {
                hwnd: raw,
                progress: 0.0,
                visible: false,
                finishing: false,
                finish_hold: 0,
                ticking: Arc::new(AtomicBool::new(false)),
            }
        }
    }

    #[cfg(not(windows))]
    pub fn new(_window: &Window) -> Self {
        Self {
            progress: 0.0,
            visible: false,
            finishing: false,
            finish_hold: 0,
            ticking: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn start(&mut self, window: &Window, proxy: &EventLoopProxy<AppEvent>) {
        self.finishing = false;
        self.finish_hold = 0;
        self.progress = self.progress.max(0.08).min(0.25);
        self.visible = true;
        self.apply_geometry(window);
        self.spawn_ticker(proxy.clone());
    }

    pub fn finish(&mut self, window: &Window, proxy: &EventLoopProxy<AppEvent>) {
        if !self.visible {
            return;
        }
        self.finishing = true;
        self.apply_geometry(window);
        self.spawn_ticker(proxy.clone());
    }

    pub fn hide(&mut self) {
        self.visible = false;
        self.finishing = false;
        self.finish_hold = 0;
        self.progress = 0.0;
        self.ticking.store(false, Ordering::Release);
        #[cfg(windows)]
        self.set_native_visible(false);
    }

    /// Advances animation by one frame. Returns `true` when the bar finishes hiding.
    pub fn tick(&mut self, window: &Window) -> bool {
        if !self.visible {
            self.ticking.store(false, Ordering::Release);
            return true;
        }

        if self.finishing {
            if self.progress < 0.995 {
                self.progress += (1.0 - self.progress) * 0.38;
                if self.progress > 0.995 {
                    self.progress = 1.0;
                }
                self.apply_geometry(window);
                return false;
            }
            self.finish_hold = self.finish_hold.saturating_add(1);
            if self.finish_hold >= 5 {
                self.hide();
                return true;
            }
            return false;
        }

        // Brisk start, smooth asymptotic glide while waiting on DNS/TLS.
        self.progress += (0.86 - self.progress) * 0.042;
        self.apply_geometry(window);
        false
    }

    pub fn sync_resize(&self, window: &Window) {
        if self.visible {
            self.apply_geometry(window);
        }
    }

    fn spawn_ticker(&self, proxy: EventLoopProxy<AppEvent>) {
        if self
            .ticking
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let flag = Arc::clone(&self.ticking);
        thread::spawn(move || {
            while flag.load(Ordering::Acquire) {
                thread::sleep(Duration::from_millis(16));
                if !flag.load(Ordering::Acquire) {
                    break;
                }
                if proxy.send_event(AppEvent::ProgressTick).is_err() {
                    flag.store(false, Ordering::Release);
                    break;
                }
            }
        });
    }

    #[cfg(windows)]
    fn apply_geometry(&self, window: &Window) {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, ShowWindow, HWND_TOP, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_SHOWNOACTIVATE,
        };

        if self.hwnd == 0 {
            return;
        }
        let Ok(pos) = window.inner_position() else {
            return;
        };
        let inner = window.inner_size();
        let height = (BAR_HEIGHT_LOGICAL * window.scale_factor()).round().max(2.0) as i32;
        let width = ((inner.width as f32) * self.progress.clamp(0.0, 1.0))
            .round()
            .max(1.0) as i32;

        unsafe {
            let hwnd = HWND(self.hwnd as *mut _);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOP),
                pos.x,
                pos.y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }

    #[cfg(not(windows))]
    fn apply_geometry(&self, _window: &Window) {}

    #[cfg(windows)]
    fn set_native_visible(&self, show: bool) {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE};

        if self.hwnd == 0 {
            return;
        }
        unsafe {
            let _ = ShowWindow(
                HWND(self.hwnd as *mut _),
                if show { SW_SHOWNOACTIVATE } else { SW_HIDE },
            );
        }
    }
}
