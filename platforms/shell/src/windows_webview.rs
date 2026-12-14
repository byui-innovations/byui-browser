//! WebView2 page host used by the Windows shell.
//!
//! The BYUI toolbar remains software-painted by the shell. WebView2 is placed
//! below it as a child controller so real-world pages can use Chromium's DOM,
//! CSS, JavaScript, cookies, redirects, and TLS implementation while the
//! project continues to own the browser window and chrome.

use std::cell::RefCell;
use std::rc::Rc;

use webview2::{Controller, Environment, WebView};
use winapi::shared::windef::{HWND, RECT};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::toolbar;

struct State {
    controller: Option<Controller>,
    webview: Option<WebView>,
    pending_url: String,
    bounds: RECT,
}

/// Owns the WebView2 controller embedded in the BYUI top-level window.
pub(crate) struct NativeWebView {
    state: Rc<RefCell<State>>,
}

impl NativeWebView {
    /// Starts the asynchronous WebView2 environment/controller creation.
    ///
    /// WebView2 invokes the completion handlers on the window's UI thread.
    /// Until those callbacks finish, navigation and bounds are retained in
    /// `State` and applied as soon as the controller exists.
    pub(crate) fn new(window: &winit::window::Window, initial_url: &str) -> Option<Self> {
        let hwnd = hwnd(window)?;
        let bounds = page_bounds(window)?;
        let state = Rc::new(RefCell::new(State {
            controller: None,
            webview: None,
            pending_url: initial_url.to_owned(),
            bounds,
        }));
        let callback_state = Rc::clone(&state);
        let result = Environment::builder().build(move |environment| {
            let environment = environment?;
            let controller_state = Rc::clone(&callback_state);
            environment.create_controller(hwnd, move |controller| {
                let controller = controller?;
                controller.put_bounds(controller_state.borrow().bounds)?;
                controller.put_is_visible(true)?;
                let webview = controller.get_webview()?;
                webview.add_navigation_starting(|_, args| {
                    log::debug!("WebView2 navigation starting: {}", args.get_uri()?);
                    Ok(())
                })?;
                webview.add_navigation_completed(|_, args| {
                    log::debug!(
                        "WebView2 navigation completed: success={} error={:?}",
                        args.get_is_success()?,
                        args.get_web_error_status()?
                    );
                    Ok(())
                })?;
                webview.add_process_failed(|_, args| {
                    log::error!(
                        "WebView2 process failed: {:?}",
                        args.get_process_failed_kind()?
                    );
                    Ok(())
                })?;
                let same_tab_webview = webview.clone();
                webview.add_new_window_requested(move |_, args| {
                    log::debug!("WebView2 requested a new window: {}", args.get_uri()?);
                    args.put_new_window(same_tab_webview.clone())?;
                    args.put_handled(true)?;
                    Ok(())
                })?;
                let url = controller_state.borrow().pending_url.clone();
                webview.navigate(&url)?;
                let mut state = controller_state.borrow_mut();
                state.webview = Some(webview);
                state.controller = Some(controller);
                Ok(())
            })
        });
        if let Err(error) = result {
            log::error!("WebView2 environment creation failed: {error}");
            return None;
        }
        Some(Self { state })
    }

    /// Updates the page rectangle after a native window resize or DPI change.
    pub(crate) fn resize(&self, window: &winit::window::Window) {
        let Some(bounds) = page_bounds(window) else {
            return;
        };
        let mut state = self.state.borrow_mut();
        state.bounds = bounds;
        if let Some(controller) = &state.controller
            && let Err(error) = controller.put_bounds(bounds)
        {
            log::warn!("WebView2 resize failed: {error}");
        }
    }

    /// Navigates the embedded page to `url`.
    pub(crate) fn navigate(&self, url: &str) {
        let mut state = self.state.borrow_mut();
        state.pending_url = url.to_owned();
        if let Some(webview) = &state.webview
            && let Err(error) = webview.navigate(url)
        {
            log::warn!("WebView2 navigation failed: {error}");
        }
    }

    /// Moves the WebView2 history backward when possible.
    pub(crate) fn back(&self) {
        if let Some(webview) = &self.state.borrow().webview
            && webview.get_can_go_back().unwrap_or(false)
        {
            let _ = webview.go_back();
        }
    }

    /// Moves the WebView2 history forward when possible.
    pub(crate) fn forward(&self) {
        if let Some(webview) = &self.state.borrow().webview
            && webview.get_can_go_forward().unwrap_or(false)
        {
            let _ = webview.go_forward();
        }
    }

    /// Reloads the currently displayed page.
    pub(crate) fn reload(&self) {
        if let Some(webview) = &self.state.borrow().webview {
            let _ = webview.reload();
        }
    }
}

fn hwnd(window: &winit::window::Window) -> Option<HWND> {
    let handle = window.window_handle().ok()?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return None;
    };
    Some(handle.hwnd.get() as HWND)
}

fn page_bounds(window: &winit::window::Window) -> Option<RECT> {
    let size = window.inner_size();
    let top = (toolbar::PAGE_TOP * window.scale_factor()).round() as i32;
    let width = i32::try_from(size.width).ok()?;
    let height = i32::try_from(size.height).ok()?;
    Some(RECT {
        left: 0,
        top,
        right: width,
        bottom: height,
    })
}
