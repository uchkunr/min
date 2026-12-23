use crate::adblock::AdBlocker;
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
    OpenUrlInNewTab { url: String },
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
    ProgressTick,
    NavigationStarted { tab_id: u64 },
    NavigationFinished { tab_id: u64 },
    UrlChanged { tab_id: u64, url: String },
    NavigationFailed {
        tab_id: u64,
        url: String,
        reason: String,
    },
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

/// Configures WebView2 settings, installs a native AcceleratorKeyPressed hook,
/// disables Edge's built-in error page, and enables safe AdGuard DNS ad blocking.
#[cfg(windows)]
pub fn configure_webview(
    webview: &WebView,
    proxy: EventLoopProxy<AppEvent>,
    is_overlay: bool,
    tab_id: Option<u64>,
    adblocker: Option<AdBlocker>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Settings3, ICoreWebView2_2, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
        COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET,
        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED,
        COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE,
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED,
        COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED,
        COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED,
        COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE,
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT,
        COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
    };
    use webview2_com::{
        take_pwstr, AcceleratorKeyPressedEventHandler, NavigationCompletedEventHandler,
        NavigationStartingEventHandler, WebResourceRequestedEventHandler,
    };
    use windows::core::{BOOL, HSTRING, Interface, PWSTR};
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
                let _ = settings.SetIsBuiltInErrorPageEnabled(false);
                // Keep context menu enabled on normal pages for copy/paste in auth forms.
                let _ = settings.SetAreDefaultContextMenusEnabled(!is_overlay);
                if let Ok(settings3) = settings.cast::<ICoreWebView2Settings3>() {
                    let _ = settings3.SetAreBrowserAcceleratorKeysEnabled(false);
                }
            }

            if let Some(tid) = tab_id {
                let start_proxy = proxy.clone();
                let mut start_token: i64 = 0;
                let start_handler =
                    NavigationStartingEventHandler::create(Box::new(move |_sender, _args| {
                        let _ = start_proxy.send_event(AppEvent::NavigationStarted { tab_id: tid });
                        Ok(())
                    }));
                let _ = core.add_NavigationStarting(&start_handler, &mut start_token);

                let nav_proxy = proxy.clone();
                let mut nav_token: i64 = 0;
                let nav_handler =
                    NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                        let _ = nav_proxy.send_event(AppEvent::NavigationFinished { tab_id: tid });
                        let Some(args) = args else {
                            return Ok(());
                        };
                        let mut ok = BOOL(1);
                        if args.IsSuccess(&mut ok).is_err() || ok.as_bool() {
                            return Ok(());
                        }
                        let mut status = Default::default();
                        if args.WebErrorStatus(&mut status).is_err() {
                            return Ok(());
                        }
                        // UNKNOWN is returned for HTTP error responses (404, 500, etc.) that
                        // already have a valid response body from the server — keep them intact.
                        if status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED
                            || status == COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED
                            || status == COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN
                        {
                            return Ok(());
                        }

                        let reason = match status {
                            s if s == COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => {
                                "Host could not be resolved"
                            }
                            s if s == COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT
                                || s == COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE =>
                            {
                                "Could not connect to server"
                            }
                            s if s == COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET => {
                                "Connection was reset"
                            }
                            s if s == COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => {
                                "No internet connection"
                            }
                            s if s == COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => {
                                "Connection timed out"
                            }
                            s if s == COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED => {
                                "Too many redirects"
                            }
                            s if s
                                == COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE =>
                            {
                                "Invalid server response"
                            }
                            s if s
                                == COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT
                                || s == COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED
                                || s == COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID
                                || s == COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED =>
                            {
                                "Certificate verification failed"
                            }
                            _ => "Page failed to load",
                        };

                        let mut url = String::new();
                        if let Some(wv) = sender {
                            let mut uri_ptr = PWSTR::null();
                            if wv.Source(&mut uri_ptr).is_ok() && !uri_ptr.is_null() {
                                url = take_pwstr(uri_ptr);
                            }
                        }

                        let _ = nav_proxy.send_event(AppEvent::NavigationFailed {
                            tab_id: tid,
                            url,
                            reason: reason.to_string(),
                        });
                        Ok(())
                    }));
                let _ = core.add_NavigationCompleted(&nav_handler, &mut nav_token);
            }

            if !is_overlay {
                if let Some(blocker) = adblocker {
                    if let Ok(env) = core
                        .cast::<ICoreWebView2_2>()
                        .and_then(|c2| c2.Environment())
                    {
                        let _ = core.AddWebResourceRequestedFilter(
                            &HSTRING::from("*"),
                            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                        );
                        let mut wr_token: i64 = 0;
                        let wr_handler =
                            WebResourceRequestedEventHandler::create(Box::new(move |_s, args| {
                                let Some(args) = args else {
                                    return Ok(());
                                };

                                // Never block top-level document navigations or OAuth redirects.
                                let mut ctx = Default::default();
                                if args.ResourceContext(&mut ctx).is_ok()
                                    && ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT
                                {
                                    return Ok(());
                                }

                                let Ok(req) = args.Request() else {
                                    return Ok(());
                                };
                                let mut uri_ptr = PWSTR::null();
                                if req.Uri(&mut uri_ptr).is_err() || uri_ptr.is_null() {
                                    return Ok(());
                                }
                                let uri = take_pwstr(uri_ptr);

                                if blocker.is_blocked(&uri) {
                                    if let Ok(resp) = env.CreateWebResourceResponse(
                                        None,
                                        403,
                                        &HSTRING::from("Blocked"),
                                        &HSTRING::from(""),
                                    ) {
                                        let _ = args.SetResponse(&resp);
                                    }
                                }
                                Ok(())
                            }));
                        let _ = core.add_WebResourceRequested(&wr_handler, &mut wr_token);
                    }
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
pub fn configure_webview(
    _webview: &WebView,
    _proxy: EventLoopProxy<AppEvent>,
    _is_overlay: bool,
    _tab_id: Option<u64>,
    _adblocker: Option<AdBlocker>,
) {
}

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
