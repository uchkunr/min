#[cfg(windows)]
use crate::keybindings::{self, Modifiers};
use crate::keybindings::KeyAction;
use tao::event_loop::EventLoopProxy;
use tao::window::Window;
use wry::WebView;

#[derive(Debug, Clone)]
pub enum AppEvent {
    Action(KeyAction),
    Navigate { tab_id: u64, raw: String },
    NavigateActive { raw: String },
    SwitchTab(usize),
    CloseCommandBar,
    HideOverlay(u64),
    RequestData,
    WarmSpareTab,
    RequestSuggestions { is_overlay: bool, query: String },
    SuggestionsReady {
        seq: u64,
        is_overlay: bool,
        query: String,
        items: Vec<String>,
    },
    DragWindow,
    ToggleMaximize,
    UrlChanged { tab_id: u64, url: String },
    ThemeColorChanged { tab_id: u64, rgb: (u8, u8, u8) },
}

#[cfg(windows)]
pub fn apply_window_style(window: &Window) {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };
    use windows::Win32::Graphics::Gdi::CreateSolidBrush;
    use windows::Win32::UI::WindowsAndMessaging::{SetClassLongPtrW, GCLP_HBRBACKGROUND};

    let hwnd = HWND(window.hwnd() as *mut _);
    unsafe {
        // Replace the default white Win32 window background brush with dark #0b0b0d
        // so switching or revealing child WebViews never flashes white.
        let dark_brush = CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x000D0B0B));
        SetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND, dark_brush.0 as isize);

        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            std::mem::size_of_val(&corner) as u32,
        );
    }
    set_window_border_color(window, (11, 11, 13));
}

#[cfg(windows)]
pub fn set_window_border_color(window: &Window, rgb: (u8, u8, u8)) {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    };

    let (r, g, b) = rgb;
    // Windows COLORREF is 0x00BBGGRR
    let colorref: u32 = ((b as u32) << 16) | ((g as u32) << 8) | (r as u32);
    let luminance = 0.299 * (r as f32) + 0.587 * (g as f32) + 0.114 * (b as f32);
    let dark: u32 = if luminance < 128.0 { 1 } else { 0 };

    let hwnd = HWND(window.hwnd() as *mut _);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as *const _,
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &colorref as *const _ as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

#[cfg(not(windows))]
pub fn apply_window_style(_window: &Window) {}

#[cfg(not(windows))]
pub fn set_window_border_color(_window: &Window, _rgb: (u8, u8, u8)) {}

#[cfg(windows)]
pub fn snapshot_direct_child_hwnds(window: &Window) -> Vec<isize> {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumChildWindows, GetParent};
    use windows::core::BOOL;

    struct Ctx {
        parent: HWND,
        out: Vec<isize>,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut Ctx);
        if GetParent(hwnd).ok() == Some(ctx.parent) {
            ctx.out.push(hwnd.0 as isize);
        }
        BOOL(1)
    }

    let parent = HWND(window.hwnd() as *mut _);
    let mut ctx = Ctx {
        parent,
        out: Vec::new(),
    };
    unsafe {
        let _ = EnumChildWindows(Some(parent), Some(enum_cb), LPARAM(&mut ctx as *mut _ as isize));
    }
    ctx.out
}

#[cfg(not(windows))]
pub fn snapshot_direct_child_hwnds(_window: &Window) -> Vec<isize> {
    Vec::new()
}

/// Raises the given direct child HWND to the top of its siblings' Z-order.
#[cfg(windows)]
pub fn raise_hwnd_to_top(hwnd_raw: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };

    if hwnd_raw == 0 {
        return;
    }
    unsafe {
        let _ = SetWindowPos(
            HWND(hwnd_raw as *mut _),
            Some(HWND_TOP),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

#[cfg(not(windows))]
pub fn raise_hwnd_to_top(_hwnd_raw: isize) {}

/// Configures WebView2 settings and installs a native AcceleratorKeyPressed
/// hook so keybindings work even inside cross-origin iframes and OAuth pages.
#[cfg(windows)]
pub fn configure_webview(webview: &WebView, proxy: EventLoopProxy<AppEvent>, is_overlay: bool) {
    use webview2_com::AcceleratorKeyPressedEventHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Settings3, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
        COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
    };
    use windows::core::Interface;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
    };
    use wry::WebViewExtWindows;

    let controller = webview.controller();
    unsafe {
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(settings) = core.Settings() {
                let _ = settings.SetAreDevToolsEnabled(false);
                let _ = settings.SetIsStatusBarEnabled(false);
                let _ = settings.SetIsZoomControlEnabled(false);
                // Keep context menu enabled on normal pages for copy/paste in auth forms.
                let _ = settings.SetAreDefaultContextMenusEnabled(!is_overlay);
                if let Ok(settings3) = settings.cast::<ICoreWebView2Settings3>() {
                    let _ = settings3.SetAreBrowserAcceleratorKeysEnabled(false);
                }
            }
        }

        let mut token: i64 = 0;
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_sender, args| {
            let Some(args) = args else {
                return Ok(());
            };

            let mut kind = Default::default();
            if args.KeyEventKind(&mut kind).is_err() {
                return Ok(());
            }

            if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
            {
                return Ok(());
            }

            let mut vk: u32 = 0;
            if args.VirtualKey(&mut vk).is_err() {
                return Ok(());
            }

            let mods = Modifiers {
                ctrl: (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0,
                shift: (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0,
                alt: (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0,
            };

            if let Some(action) = keybindings::resolve(mods, vk) {
                let _ = args.SetHandled(true);
                let _ = proxy.send_event(AppEvent::Action(action));
            }

            Ok(())
        }));

        let _ = controller.add_AcceleratorKeyPressed(&handler, &mut token);
    }
}

#[cfg(not(windows))]
pub fn configure_webview(_webview: &WebView, _proxy: EventLoopProxy<AppEvent>, _is_overlay: bool) {}

#[cfg(windows)]
pub use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment;

#[cfg(windows)]
pub fn extract_environment(webview: &WebView) -> Option<ICoreWebView2Environment> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_2;
    use windows::core::Interface;
    use wry::WebViewExtWindows;

    unsafe {
        webview
            .controller()
            .CoreWebView2()
            .ok()?
            .cast::<ICoreWebView2_2>()
            .ok()?
            .Environment()
            .ok()
    }
}

/// GPU-accelerated Chromium flags for WebView2 on Windows (DirectComposition / D3D11).
#[cfg(windows)]
pub const GPU_BROWSER_ARGS: &str =
    "--ignore-gpu-blocklist --enable-gpu-rasterization --enable-zero-copy --enable-accelerated-2d-canvas";
