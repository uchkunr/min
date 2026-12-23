#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adblock;
mod history;
mod json_viewer;
mod keybindings;
mod navigation;
mod platform;
mod progress;
mod suggest;
mod ui;

use std::path::PathBuf;

use adblock::AdBlocker;
use history::HistoryStore;
use keybindings::KeyAction;
use platform::AppEvent;
use progress::ProgressBar;
use serde_json::{json, Value};
use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Fullscreen, Window, WindowBuilder};
use wry::{NewWindowResponse, Rect, WebContext, WebView, WebViewBuilder};
#[cfg(windows)]
use wry::WebViewBuilderExtWindows;

const DEFAULT_WIDTH: f64 = 1280.0;
const DEFAULT_HEIGHT: f64 = 820.0;
const MIN_WIDTH: f64 = 520.0;
const MIN_HEIGHT: f64 = 360.0;

const START_PAGE_COLOR: (u8, u8, u8) = (11, 11, 13);

struct Tab {
    id: u64,
    webview: WebView,
    current_url: String,
    is_start_page: bool,
    is_error_page: bool,
    is_loading: bool,
    is_blurred: bool,
    theme_color: (u8, u8, u8),
}

struct BrowserState {
    window: Window,
    proxy: EventLoopProxy<AppEvent>,
    web_context: WebContext,
    adblocker: AdBlocker,
    #[cfg(windows)]
    shared_env: Option<platform::ICoreWebView2Environment>,
    history: HistoryStore,
    progress: ProgressBar,
    overlay: WebView,
    overlay_hwnd: isize,
    overlay_open: bool,
    overlay_gen: u64,
    suggest_seq: u64,
    tabs: Vec<Tab>,
    spare_tab: Option<Tab>,
    active_idx: usize,
    next_tab_id: u64,
}

impl BrowserState {
    fn new(window: Window, proxy: EventLoopProxy<AppEvent>) -> wry::Result<Self> {
        let data_dir = app_data_directory();
        let profile_dir = data_dir.join("profile");
        let _ = std::fs::create_dir_all(&profile_dir);

        let history = HistoryStore::load(data_dir.join("recent.json"));
        let adblocker = AdBlocker::new(data_dir.join("adblock.txt"));
        let progress = ProgressBar::new(&window);
        let mut web_context = WebContext::new(Some(profile_dir));

        let before = platform::snapshot_direct_child_hwnds(&window);
        let initial_bounds = Rect {
            position: PhysicalPosition::new(0, 0).into(),
            size: window.inner_size().into(),
        };
        let overlay = build_overlay(&window, &mut web_context, initial_bounds, proxy.clone())?;
        #[cfg(windows)]
        let shared_env = platform::extract_environment(&overlay);
        let after = platform::snapshot_direct_child_hwnds(&window);
        let overlay_hwnd = after
            .into_iter()
            .find(|h| !before.contains(h))
            .unwrap_or(0);

        let mut state = Self {
            window,
            proxy,
            web_context,
            adblocker,
            #[cfg(windows)]
            shared_env,
            history,
            progress,
            overlay,
            overlay_hwnd,
            overlay_open: false,
            overlay_gen: 0,
            suggest_seq: 0,
            tabs: Vec::new(),
            spare_tab: None,
            active_idx: 0,
            next_tab_id: 1,
        };

        state.create_tab()?;
        state.schedule_warm_spare();
        Ok(state)
    }

    fn content_bounds(&self) -> Rect {
        let size = self.window.inner_size();
        Rect {
            position: PhysicalPosition::new(0, 0).into(),
            size: size.into(),
        }
    }

    fn sync_bounds(&self, _new_size: Option<PhysicalSize<u32>>) {
        let bounds = self.content_bounds();
        for tab in &self.tabs {
            let _ = tab.webview.set_bounds(bounds);
        }
        if let Some(spare) = &self.spare_tab {
            let _ = spare.webview.set_bounds(bounds);
        }
        let _ = self.overlay.set_bounds(bounds);
        self.progress.sync_resize(&self.window);
    }

    fn palette_payload(&self) -> Value {
        let has_site_tab = self.tabs.iter().any(|t| !t.is_start_page);
        let tabs: Vec<Value> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| !has_site_tab || !t.is_start_page)
            .map(|(i, t)| {
                let label = if t.is_start_page || t.current_url.is_empty() {
                    "Home".to_string()
                } else {
                    history::compact_label(&t.current_url)
                };
                json!({
                    "index": i,
                    "label": label,
                    "url": t.current_url,
                })
            })
            .collect();

        json!({
            "tabs": tabs,
            "recent": self.history.items(),
            "activeTab": self.active_idx,
        })
    }

    fn push_start_page_data(&self) {
        let payload = self.palette_payload().to_string();
        let script = format!("window.__minSetData && window.__minSetData({payload});");
        for tab in &self.tabs {
            if tab.is_start_page {
                let _ = tab.webview.evaluate_script(&script);
            }
        }
        if let Some(spare) = &self.spare_tab {
            let _ = spare.webview.evaluate_script(&script);
        }
    }

    fn set_active_blur(&mut self, blurred: bool) {
        if let Some(tab) = self.tabs.get_mut(self.active_idx) {
            if tab.is_blurred == blurred {
                return;
            }
            tab.is_blurred = blurred;
            let js = if blurred {
                ui::PAGE_BLUR_ON_JS
            } else {
                ui::PAGE_BLUR_OFF_JS
            };
            let _ = tab.webview.evaluate_script(js);
        }
    }

    fn schedule_warm_spare(&self) {
        if self.spare_tab.is_some() {
            return;
        }
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(120));
            let _ = proxy.send_event(AppEvent::WarmSpareTab);
        });
    }

    fn build_tab_webview(
        &mut self,
        visible: bool,
        focused: bool,
        initial_url: Option<&str>,
    ) -> wry::Result<Tab> {
        let tab_id = self.next_tab_id;
        self.next_tab_id += 1;

        let bounds = self.content_bounds();
        let nav_proxy = self.proxy.clone();
        let ipc_proxy = self.proxy.clone();

        let popup_proxy = self.proxy.clone();
        let popup_blocker = self.adblocker.clone();
        let mut builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
            .with_devtools(false)
            .with_visible(visible)
            .with_focused(focused)
            .with_bounds(bounds)
            .with_background_color((11, 11, 13, 255))
            .with_initialization_script(ui::TOP_DRAG_SCRIPT)
            .with_initialization_script(json_viewer::JSON_VIEWER_SCRIPT)
            .with_new_window_req_handler(move |url, features| {
                // Drop ad/tracker popups outright without opening any window or tab.
                if popup_blocker.is_blocked(&url) {
                    return NewWindowResponse::Deny;
                }
                // Keep real OAuth/SSO popups in a native child window so window.opener works.
                if is_auth_popup(&url, features.size.is_some()) {
                    return NewWindowResponse::Allow;
                }
                // Open Ctrl+Click, middle-click, and target="_blank" links as tabs inside min.
                if url.starts_with("http://") || url.starts_with("https://") {
                    let _ = popup_proxy.send_event(AppEvent::OpenUrlInNewTab { url });
                }
                NewWindowResponse::Deny
            })
            .with_navigation_handler(move |url| {
                let _ = nav_proxy.send_event(AppEvent::UrlChanged { tab_id, url });
                true
            })
            .with_ipc_handler(move |req| {
                if let Ok(msg) = serde_json::from_str::<Value>(req.body()) {
                    match msg.get("type").and_then(Value::as_str) {
                        Some("navigate") => {
                            if let Some(raw) = msg.get("value").and_then(Value::as_str) {
                                let _ = ipc_proxy.send_event(AppEvent::Navigate {
                                    tab_id,
                                    raw: raw.to_string(),
                                });
                            }
                        }
                        Some("switch_tab") => {
                            if let Some(idx) = msg.get("index").and_then(Value::as_u64) {
                                let _ = ipc_proxy.send_event(AppEvent::SwitchTab(idx as usize));
                            }
                        }
                        Some("ready") => {
                            let _ = ipc_proxy.send_event(AppEvent::RequestData);
                        }
                        Some("suggest") => {
                            if let Some(q) = msg.get("query").and_then(Value::as_str) {
                                let _ = ipc_proxy.send_event(AppEvent::RequestSuggestions {
                                    is_overlay: false,
                                    query: q.to_string(),
                                });
                            }
                        }
                        Some("drag_window") => {
                            let _ = ipc_proxy.send_event(AppEvent::DragWindow);
                        }
                        Some("toggle_maximize") => {
                            let _ = ipc_proxy.send_event(AppEvent::ToggleMaximize);
                        }
                        Some("theme_color") => {
                            if let (Some(r), Some(g), Some(b)) = (
                                msg.get("r").and_then(Value::as_u64),
                                msg.get("g").and_then(Value::as_u64),
                                msg.get("b").and_then(Value::as_u64),
                            ) {
                                let _ = ipc_proxy.send_event(AppEvent::ThemeColorChanged {
                                    tab_id,
                                    rgb: (r.min(255) as u8, g.min(255) as u8, b.min(255) as u8),
                                });
                            }
                        }
                        #[cfg(not(windows))]
                        Some("key_action") => {
                            if let Some(action) = parse_key_action(&msg) {
                                let _ = ipc_proxy.send_event(AppEvent::Action(action));
                            }
                        }
                        _ => {}
                    }
                }
            });

        #[cfg(windows)]
        {
            builder = builder.with_additional_browser_args(platform::GPU_BROWSER_ARGS);
            if let Some(env) = self.shared_env.clone() {
                builder = builder.with_environment(env);
            }
        }

        #[cfg(not(windows))]
        {
            builder = builder.with_initialization_script(ui::KEYBINDING_FALLBACK_SCRIPT);
        }

        let is_start_page = initial_url.is_none();
        if let Some(url) = initial_url {
            builder = builder.with_url(url);
        } else {
            builder = builder.with_html(ui::start_page_html());
        }

        let webview = builder.build_as_child(&self.window)?;
        platform::configure_webview(
            &webview,
            self.proxy.clone(),
            false,
            Some(tab_id),
            Some(self.adblocker.clone()),
        );

        Ok(Tab {
            id: tab_id,
            webview,
            current_url: initial_url.unwrap_or("").to_string(),
            is_start_page,
            is_error_page: false,
            is_loading: initial_url.is_some(),
            is_blurred: false,
            theme_color: START_PAGE_COLOR,
        })
    }

    fn warm_spare_tab(&mut self) {
        if self.spare_tab.is_some() {
            return;
        }
        if let Ok(tab) = self.build_tab_webview(false, false, None) {
            self.spare_tab = Some(tab);
        }
    }

    fn create_tab(&mut self) -> wry::Result<()> {
        self.force_hide_overlay();

        // Allow at most 1 empty home/start tab at a time.
        if let Some(existing_home_idx) = self.tabs.iter().position(|t| t.is_start_page) {
            if existing_home_idx != self.active_idx {
                self.switch_to(existing_home_idx);
            } else {
                self.focus_active();
            }
            return Ok(());
        }

        let (tab, was_prewarmed) = if let Some(spare) = self.spare_tab.take() {
            (spare, true)
        } else {
            (self.build_tab_webview(true, true, None)?, false)
        };

        let old_idx = if self.tabs.is_empty() {
            None
        } else {
            Some(self.active_idx)
        };

        let bounds = self.content_bounds();
        self.tabs.push(tab);
        self.active_idx = self.tabs.len() - 1;
        self.sync_active_border();

        if was_prewarmed {
            let payload = self.palette_payload().to_string();
            let active = &self.tabs[self.active_idx];
            let _ = active.webview.set_bounds(bounds);
            let _ = active.webview.set_visible(true);
            let script =
                format!("window.__minResetStartPage && window.__minResetStartPage({payload});");
            let _ = active.webview.evaluate_script(&script);
            let _ = active.webview.focus();
        } else {
            self.push_start_page_data();
            self.focus_active();
        }

        // Hide the previous tab AFTER showing the new one to avoid a blank flash.
        if let Some(prev) = old_idx {
            let _ = self.tabs[prev].webview.set_visible(false);
        }

        self.schedule_warm_spare();
        Ok(())
    }

    fn switch_to(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.force_hide_overlay();
        if index == self.active_idx {
            self.focus_active();
            return;
        }
        let prev = self.active_idx;
        self.active_idx = index;
        let _ = self.tabs[self.active_idx].webview.set_bounds(self.content_bounds());
        let _ = self.tabs[self.active_idx].webview.set_visible(true);
        let _ = self.tabs[prev].webview.set_visible(false);
        self.sync_active_border();
        self.sync_active_progress();
        self.push_start_page_data();
        self.focus_active();
    }

    fn next_tab(&mut self) {
        self.cycle_site_tab(true);
    }

    fn prev_tab(&mut self) {
        self.cycle_site_tab(false);
    }

    /// Cycles strictly through loaded website tabs so empty home/search screens
    /// never interrupt Ctrl+Tab switching.
    fn cycle_site_tab(&mut self, forward: bool) {
        let site_indices: Vec<usize> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.is_start_page)
            .map(|(i, _)| i)
            .collect();

        if site_indices.is_empty() {
            return;
        }

        let target = if let Some(pos) = site_indices.iter().position(|&i| i == self.active_idx) {
            if site_indices.len() == 1 {
                return;
            }
            let next_pos = if forward {
                (pos + 1) % site_indices.len()
            } else {
                (pos + site_indices.len() - 1) % site_indices.len()
            };
            site_indices[next_pos]
        } else if forward {
            site_indices[0]
        } else {
            site_indices[site_indices.len() - 1]
        };

        self.switch_to(target);
    }

    fn close_tab_or_window(&mut self, control_flow: &mut ControlFlow) {
        if self.tabs.len() <= 1 {
            *control_flow = ControlFlow::Exit;
            return;
        }

        self.close_command_bar();
        let removed = self.tabs.remove(self.active_idx);
        let _ = removed.webview.set_visible(false);
        drop(removed);

        if self.active_idx >= self.tabs.len() {
            self.active_idx = self.tabs.len() - 1;
        }

        let _ = self.tabs[self.active_idx].webview.set_visible(true);
        self.sync_active_border();
        self.sync_active_progress();
        self.push_start_page_data();
        self.focus_active();
    }

    fn open_url_in_new_tab(&mut self, url: String) {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return;
        }
        self.force_hide_overlay();

        // Build directly with initial URL so the home search screen never flashes.
        let Ok(tab) = self.build_tab_webview(true, true, Some(&url)) else {
            return;
        };

        let old_idx = if self.tabs.is_empty() {
            None
        } else {
            Some(self.active_idx)
        };

        self.tabs.push(tab);
        self.active_idx = self.tabs.len() - 1;

        if let Some(prev) = old_idx {
            let _ = self.tabs[prev].webview.set_visible(false);
        }

        self.sync_active_border();
        self.progress.start(&self.window, &self.proxy);
        self.push_start_page_data();
        self.focus_active();
    }

    fn navigate_tab(&mut self, tab_id: u64, raw: &str) {
        let Some(url) = navigation::resolve_input(raw) else {
            return;
        };
        let label = if raw.trim().starts_with("http://") || raw.trim().starts_with("https://") {
            None
        } else {
            Some(raw.trim())
        };
        self.history.record(&url, label);

        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
            // Immediately clear the home search box while waiting on DNS/redirects.
            if tab.is_start_page {
                let _ = tab.webview.evaluate_script(
                    "document.body && (document.body.style.opacity = '0');",
                );
            }
            tab.is_start_page = false;
            tab.is_error_page = false;
            tab.is_loading = true;
            tab.is_blurred = false;
            tab.current_url = url.clone();
            let _ = tab.webview.load_url(&url);
        }
        if self.tabs.get(self.active_idx).map(|t| t.id) == Some(tab_id) {
            self.progress.start(&self.window, &self.proxy);
        }
        self.push_start_page_data();
    }

    fn navigate_active(&mut self, raw: &str) {
        self.close_command_bar();
        let Some(tab_id) = self.tabs.get(self.active_idx).map(|t| t.id) else {
            return;
        };
        self.navigate_tab(tab_id, raw);
        self.focus_active();
    }

    fn open_command_bar(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.active_idx) {
            if !tab.is_start_page {
                if let Ok(live_url) = tab.webview.url() {
                    if live_url.starts_with("http://") || live_url.starts_with("https://") {
                        tab.current_url = live_url;
                    }
                }
            }
        }

        let current_url = self
            .tabs
            .get(self.active_idx)
            .map(|t| t.current_url.as_str())
            .unwrap_or("");
        let url_json = serde_json::to_string(current_url).unwrap_or_else(|_| "\"\"".into());
        let payload = self.palette_payload().to_string();

        self.overlay_gen += 1;
        self.progress.hide();
        self.set_active_blur(true);
        platform::set_window_border_color(&self.window, (11, 11, 13));
        let _ = self.overlay.set_bounds(self.content_bounds());
        platform::raise_hwnd_to_top(self.overlay_hwnd);
        let _ = self.overlay.set_visible(true);
        let _ = self.overlay.focus();
        let script =
            format!("window.__minOpenCommand && window.__minOpenCommand({url_json}, {payload});");
        let _ = self.overlay.evaluate_script(&script);
        self.overlay_open = true;
    }

    fn force_hide_overlay(&mut self) {
        self.overlay_gen += 1;
        if self.overlay_open {
            self.overlay_open = false;
            self.set_active_blur(false);
            self.sync_active_border();
        }
        let _ = self.overlay.set_visible(false);
    }

    fn close_command_bar(&mut self) {
        if !self.overlay_open {
            return;
        }
        self.overlay_open = false;
        self.overlay_gen += 1;
        let gen = self.overlay_gen;
        let _ = self
            .overlay
            .evaluate_script("window.__minCloseCommand && window.__minCloseCommand();");
        self.set_active_blur(false);
        self.sync_active_border();
        self.sync_active_progress();
        self.focus_active();

        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            let _ = proxy.send_event(AppEvent::HideOverlay(gen));
        });
    }

    fn hide_overlay_if_stale(&self, gen: u64) {
        if !self.overlay_open && self.overlay_gen == gen {
            let _ = self.overlay.set_visible(false);
        }
    }

    fn request_suggestions(&mut self, is_overlay: bool, query: String) {
        self.suggest_seq += 1;
        suggest::fetch_async(self.suggest_seq, query, is_overlay, self.proxy.clone());
    }

    fn deliver_suggestions(&self, seq: u64, is_overlay: bool, query: String, items: Vec<String>) {
        if seq != self.suggest_seq {
            return;
        }
        let q_json = serde_json::to_string(&query).unwrap_or_else(|_| "\"\"".into());
        let items_json = serde_json::to_string(&items).unwrap_or_else(|_| "[]".into());
        let script = format!(
            "window.__minSetSuggestions && window.__minSetSuggestions({q_json}, {items_json});"
        );
        if is_overlay {
            if self.overlay_open {
                let _ = self.overlay.evaluate_script(&script);
            }
        } else if let Some(tab) = self.tabs.get(self.active_idx) {
            if tab.is_start_page {
                let _ = tab.webview.evaluate_script(&script);
            }
        }
    }

    fn sync_active_border(&self) {
        if let Some(tab) = self.tabs.get(self.active_idx) {
            platform::set_window_border_color(&self.window, tab.theme_color);
        }
    }

    fn on_theme_color_changed(&mut self, tab_id: u64, rgb: (u8, u8, u8)) {
        let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        let (r, g, b) = rgb;
        let tab = &mut self.tabs[idx];
        tab.theme_color = rgb;
        let _ = tab.webview.set_background_color((r, g, b, 255));
        if idx == self.active_idx && !self.overlay_open {
            platform::set_window_border_color(&self.window, rgb);
        }
    }

    fn focus_active(&self) {
        if let Some(tab) = self.tabs.get(self.active_idx) {
            let _ = tab.webview.focus();
        }
    }

    fn on_url_changed(&mut self, tab_id: u64, url: String) {
        if url.starts_with("http://") || url.starts_with("https://") {
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                tab.is_start_page = false;
                tab.is_error_page = false;
                tab.is_blurred = false;
                tab.current_url = url;
            }
        }
    }

    fn on_navigation_started(&mut self, tab_id: u64) {
        let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        if self.tabs[idx].is_start_page || self.tabs[idx].is_error_page {
            return;
        }
        self.tabs[idx].is_loading = true;
        if idx == self.active_idx && !self.overlay_open {
            self.progress.start(&self.window, &self.proxy);
        }
    }

    fn on_navigation_finished(&mut self, tab_id: u64) {
        let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        self.tabs[idx].is_loading = false;
        if idx == self.active_idx {
            self.progress.finish(&self.window, &self.proxy);
        }
    }

    fn sync_active_progress(&mut self) {
        if self.overlay_open {
            self.progress.hide();
            return;
        }
        let is_loading = self
            .tabs
            .get(self.active_idx)
            .map(|t| t.is_loading)
            .unwrap_or(false);
        if is_loading {
            self.progress.start(&self.window, &self.proxy);
        } else {
            self.progress.hide();
        }
    }

    fn on_navigation_failed(&mut self, tab_id: u64, url: String, reason: String) {
        let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        let target_url = if url.starts_with("http://") || url.starts_with("https://") {
            url
        } else {
            self.tabs[idx].current_url.clone()
        };
        let tab = &mut self.tabs[idx];
        tab.is_start_page = false;
        tab.is_error_page = true;
        tab.is_loading = false;
        tab.is_blurred = false;
        tab.theme_color = START_PAGE_COLOR;
        if !target_url.is_empty() {
            tab.current_url = target_url.clone();
        }
        let html = ui::error_page_html(&target_url, &reason);
        let _ = tab.webview.set_background_color((11, 11, 13, 255));
        let _ = tab.webview.load_html(&html);
        if idx == self.active_idx {
            self.progress.finish(&self.window, &self.proxy);
            if !self.overlay_open {
                platform::set_window_border_color(&self.window, START_PAGE_COLOR);
            }
        }
    }

    fn toggle_fullscreen(&self) {
        if self.window.fullscreen().is_some() {
            self.window.set_fullscreen(None);
        } else {
            self.window
                .set_fullscreen(Some(Fullscreen::Borderless(None)));
        }
    }

    fn handle_action(&mut self, action: KeyAction, control_flow: &mut ControlFlow) {
        match action {
            KeyAction::NewTab => {
                let _ = self.create_tab();
            }
            KeyAction::CloseTabOrWindow => {
                self.close_tab_or_window(control_flow);
            }
            KeyAction::CloseWindow => {
                *control_flow = ControlFlow::Exit;
            }
            KeyAction::NextTab => self.next_tab(),
            KeyAction::PrevTab => self.prev_tab(),
            KeyAction::SwitchTab(idx) => {
                let site_indices: Vec<usize> = self
                    .tabs
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| !t.is_start_page)
                    .map(|(i, _)| i)
                    .collect();
                if let Some(&target) = site_indices.get(idx) {
                    self.switch_to(target);
                }
            }
            KeyAction::OpenCommandBar => {
                if self.overlay_open {
                    self.close_command_bar();
                } else {
                    self.open_command_bar();
                }
            }
            KeyAction::Reload => {
                if let Some(tab) = self.tabs.get_mut(self.active_idx) {
                    if tab.is_error_page && !tab.current_url.is_empty() {
                        tab.is_error_page = false;
                        tab.is_loading = true;
                        let url = tab.current_url.clone();
                        let _ = tab.webview.load_url(&url);
                        self.progress.start(&self.window, &self.proxy);
                    } else if !tab.is_start_page {
                        tab.is_loading = true;
                        let _ = tab.webview.reload();
                        self.progress.start(&self.window, &self.proxy);
                    }
                }
            }
            KeyAction::GoBack => {
                if let Some(tab) = self.tabs.get(self.active_idx) {
                    let _ = tab.webview.evaluate_script("history.back()");
                }
            }
            KeyAction::GoForward => {
                if let Some(tab) = self.tabs.get(self.active_idx) {
                    let _ = tab.webview.evaluate_script("history.forward()");
                }
            }
            KeyAction::ToggleFullscreen => self.toggle_fullscreen(),
            KeyAction::Escape => {
                if self.overlay_open {
                    self.close_command_bar();
                } else if let Some(tab) = self.tabs.get(self.active_idx).filter(|t| t.is_start_page) {
                    let _ = tab.webview.evaluate_script("window.__minDismissResults?.();");
                }
            }
        }
    }
}

fn build_overlay(
    window: &Window,
    web_context: &mut WebContext,
    bounds: Rect,
    proxy: EventLoopProxy<AppEvent>,
) -> wry::Result<WebView> {
    let ipc_proxy = proxy.clone();
    let mut builder = WebViewBuilder::new_with_web_context(web_context)
        .with_devtools(false)
        .with_transparent(true)
        .with_background_color((0, 0, 0, 0))
        .with_visible(false)
        .with_focused(false)
        .with_bounds(bounds)
        .with_html(ui::command_bar_html())
        .with_ipc_handler(move |req| {
            if let Ok(msg) = serde_json::from_str::<Value>(req.body()) {
                match msg.get("type").and_then(Value::as_str) {
                    Some("navigate") => {
                        if let Some(raw) = msg.get("value").and_then(Value::as_str) {
                            let _ = ipc_proxy.send_event(AppEvent::NavigateActive {
                                raw: raw.to_string(),
                            });
                        }
                    }
                    Some("switch_tab") => {
                        if let Some(idx) = msg.get("index").and_then(Value::as_u64) {
                            let _ = ipc_proxy.send_event(AppEvent::SwitchTab(idx as usize));
                        }
                    }
                    Some("suggest") => {
                        if let Some(q) = msg.get("query").and_then(Value::as_str) {
                            let _ = ipc_proxy.send_event(AppEvent::RequestSuggestions {
                                is_overlay: true,
                                query: q.to_string(),
                            });
                        }
                    }
                    Some("close_command") => {
                        let _ = ipc_proxy.send_event(AppEvent::CloseCommandBar);
                    }
                    #[cfg(not(windows))]
                    Some("key_action") => {
                        if let Some(action) = parse_key_action(&msg) {
                            let _ = ipc_proxy.send_event(AppEvent::Action(action));
                        }
                    }
                    _ => {}
                }
            }
        });

    #[cfg(windows)]
    {
        builder = builder.with_additional_browser_args(platform::GPU_BROWSER_ARGS);
    }

    #[cfg(not(windows))]
    {
        builder = builder.with_initialization_script(ui::KEYBINDING_FALLBACK_SCRIPT);
    }

    let webview = builder.build_as_child(window)?;

    platform::configure_webview(&webview, proxy, true, None, None);
    Ok(webview)
}

#[cfg(not(windows))]
fn parse_key_action(msg: &Value) -> Option<KeyAction> {
    let ctrl = msg.get("ctrl").and_then(Value::as_bool).unwrap_or(false);
    let shift = msg.get("shift").and_then(Value::as_bool).unwrap_or(false);
    let alt = msg.get("alt").and_then(Value::as_bool).unwrap_or(false);
    let vk = msg.get("vk").and_then(Value::as_u64)? as u32;
    keybindings::resolve(keybindings::Modifiers { ctrl, shift, alt }, vk)
}

fn is_auth_popup(url: &str, has_explicit_size: bool) -> bool {
    let lower = url.to_ascii_lowercase();
    if has_explicit_size && (lower.is_empty() || lower == "about:blank") {
        return true;
    }

    let auth_host_or_path = [
        "accounts.google.com",
        "oauth2.googleapis.com",
        "login.microsoftonline.com",
        "login.live.com",
        "appleid.apple.com",
        "github.com/login/oauth",
        "gitlab.com/oauth",
        "auth0.com",
        "clerk.com",
        "clerk.dev",
        "/oauth",
        "/oauth2",
        "/authorize",
        "/sso/",
    ];

    let matches_auth = auth_host_or_path.iter().any(|p| lower.contains(p));
    // Require either an explicit popup window size for generic blank/auth popups,
    // or a known OAuth/SSO URL.
    matches_auth || (has_explicit_size && lower.contains("login"))
}

fn app_data_directory() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("min-browser")
}

fn main() -> wry::Result<()> {
    let event_loop = EventLoopBuilder::<AppEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("min")
        .with_decorations(false)
        .with_resizable(true)
        .with_inner_size(LogicalSize::new(DEFAULT_WIDTH, DEFAULT_HEIGHT))
        .with_min_inner_size(LogicalSize::new(MIN_WIDTH, MIN_HEIGHT));

    #[cfg(windows)]
    let window = {
        use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows};
        use tao::window::Icon;
        window
            .with_window_icon(Icon::from_resource(1, Some(PhysicalSize::new(16, 16))).ok())
            .with_taskbar_icon(Icon::from_resource(1, Some(PhysicalSize::new(48, 48))).ok())
    };
    #[cfg(not(windows))]
    let window = {
        let rgba = include_bytes!(concat!(env!("OUT_DIR"), "/logo.rgba"));
        window.with_window_icon(tao::window::Icon::from_rgba(rgba.to_vec(), 128, 128).ok())
    };

    let window = window
        .build(&event_loop)
        .expect("failed to create window");

    platform::apply_window_style(&window);

    let mut state = BrowserState::new(window, proxy)?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(new_size),
                ..
            } => {
                state.sync_bounds(Some(new_size));
            }
            Event::WindowEvent {
                event: WindowEvent::Moved(_),
                ..
            } => {
                state.progress.sync_resize(&state.window);
            }
            Event::WindowEvent {
                event: WindowEvent::Focused(focused),
                ..
            } => {
                if !focused {
                    state.progress.hide();
                } else {
                    state.sync_active_progress();
                }
            }
            Event::WindowEvent {
                event: WindowEvent::ScaleFactorChanged { new_inner_size, .. },
                ..
            } => {
                state.sync_bounds(Some(*new_inner_size));
            }
            Event::UserEvent(app_event) => match app_event {
                AppEvent::Action(action) => state.handle_action(action, control_flow),
                AppEvent::Navigate { tab_id, raw } => state.navigate_tab(tab_id, &raw),
                AppEvent::NavigateActive { raw } => state.navigate_active(&raw),
                AppEvent::OpenUrlInNewTab { url } => state.open_url_in_new_tab(url),
                AppEvent::SwitchTab(idx) => state.switch_to(idx),
                AppEvent::RequestData => state.push_start_page_data(),
                AppEvent::WarmSpareTab => state.warm_spare_tab(),
                AppEvent::RequestSuggestions { is_overlay, query } => {
                    state.request_suggestions(is_overlay, query);
                }
                AppEvent::SuggestionsReady {
                    seq,
                    is_overlay,
                    query,
                    items,
                } => {
                    state.deliver_suggestions(seq, is_overlay, query, items);
                }
                AppEvent::CloseCommandBar => state.close_command_bar(),
                AppEvent::HideOverlay(gen) => state.hide_overlay_if_stale(gen),
                AppEvent::DragWindow => {
                    let _ = state.window.drag_window();
                }
                AppEvent::ToggleMaximize => {
                    state
                        .window
                        .set_maximized(!state.window.is_maximized());
                }
                AppEvent::ProgressTick => {
                    let _ = state.progress.tick(&state.window);
                }
                AppEvent::NavigationStarted { tab_id } => {
                    state.on_navigation_started(tab_id);
                }
                AppEvent::NavigationFinished { tab_id } => {
                    state.on_navigation_finished(tab_id);
                }
                AppEvent::UrlChanged { tab_id, url } => state.on_url_changed(tab_id, url),
                AppEvent::NavigationFailed {
                    tab_id,
                    url,
                    reason,
                } => state.on_navigation_failed(tab_id, url, reason),
                AppEvent::ThemeColorChanged { tab_id, rgb } => {
                    state.on_theme_color_changed(tab_id, rgb);
                }
            },
            _ => {}
        }
    });
}
