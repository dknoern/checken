//! Plaid Link in a native window, the way Quicken connects a bank: a sheet
//! that slides down from Checken's own window and shows Plaid's sign-in in a
//! WebKit view (the engine Safari uses). Banks that sign in through their own
//! site (OAuth) open in a further native window, through the web view's
//! window.open handling. On systems other than the Mac, Link opens in the
//! browser instead.

#[cfg(target_os = "macos")]
mod mac {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, ProtocolObject};
    use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
    use objc2_app_kit::{NSApplication, NSAutoresizingMaskOptions, NSBackingStoreType, NSResponder, NSScreen, NSView, NSWindow, NSWindowStyleMask};
    use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL, NSURLRequest};
    use objc2_web_kit::{WKNavigationAction, WKUIDelegate, WKWebView, WKWebViewConfiguration, WKWindowFeatures};
    use std::cell::RefCell;

    pub struct Popups {
        windows: RefCell<Vec<Retained<NSWindow>>>,
    }

    define_class!(
        // The web view Plaid runs in. It takes the first click even while its
        // window isn't the active one, so a button or field never needs a
        // second click (by default the first click only activates the window).
        #[unsafe(super(WKWebView, NSView, NSResponder, NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "CheckenWebView"]
        pub struct CheckenWebView;

        impl CheckenWebView {
            #[unsafe(method(acceptsFirstMouse:))]
            fn accepts_first_mouse(&self, _event: *mut AnyObject) -> bool {
                true
            }
        }
    );

    /// Makes `window` the active one with `view` taking the keyboard, and turns
    /// on mouse-over events, so hovering and typing work straight away.
    fn take_focus(mtm: MainThreadMarker, window: &NSWindow, view: &WKWebView) {
        let app = NSApplication::sharedApplication(mtm);
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
        window.setAcceptsMouseMovedEvents(true);
        window.makeKeyAndOrderFront(None);
        window.makeFirstResponder(Some(view));
    }

    define_class!(
        // Opens the bank's own sign-in pages (window.open from Plaid Link)
        // in native windows, and closes them when the page closes itself.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "CheckenLinkUIDelegate"]
        #[ivars = Popups]
        pub struct LinkUiDelegate;

        unsafe impl NSObjectProtocol for LinkUiDelegate {}

        unsafe impl WKUIDelegate for LinkUiDelegate {
            #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
            fn create_web_view(
                &self,
                _web_view: &WKWebView,
                configuration: &WKWebViewConfiguration,
                _action: &WKNavigationAction,
                _features: &WKWindowFeatures,
            ) -> Option<Retained<WKWebView>> {
                let mtm = self.mtm();
                let (window, view) = make_window(mtm, configuration, "Sign in to your bank", 560.0, 760.0);
                unsafe { view.setUIDelegate(Some(ProtocolObject::from_ref(self))) };
                take_focus(mtm, &window, &view);
                self.ivars().windows.borrow_mut().push(window);
                Some(view)
            }

            #[unsafe(method(webViewDidClose:))]
            fn web_view_did_close(&self, web_view: &WKWebView) {
                if let Some(w) = web_view.window() {
                    w.close();
                }
            }
        }
    );

    impl LinkUiDelegate {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(Popups { windows: RefCell::new(Vec::new()) });
            unsafe { msg_send![super(this), init] }
        }

        fn close_popups(&self) {
            for w in self.ivars().windows.borrow_mut().drain(..) {
                w.close();
            }
        }
    }

    fn make_window(mtm: MainThreadMarker, config: &WKWebViewConfiguration, title: &str, w: f64, h: f64) -> (Retained<NSWindow>, Retained<WKWebView>) {
        make_window_cropped(mtm, config, title, w, h, 0.0)
    }

    /// A window `w` × `h` showing a web view. With `crop`, the web view is that
    /// much taller than the window and its bottom strip hangs below the edge,
    /// out of sight (for the empty space under Plaid's sandbox banner).
    fn make_window_cropped(
        mtm: MainThreadMarker,
        config: &WKWebViewConfiguration,
        title: &str,
        w: f64,
        h: f64,
        crop: f64,
    ) -> (Retained<NSWindow>, Retained<WKWebView>) {
        let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(w, h));
        let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Resizable;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), rect, style, NSBackingStoreType::Buffered, false)
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&NSString::from_str(title));
        // The window's own view holds the web view; AppKit counts y upwards
        // from the bottom, so a negative y puts the web view's bottom below the edge.
        let container = NSView::initWithFrame(NSView::alloc(mtm), rect);
        let web_rect = NSRect::new(NSPoint::new(0.0, -crop), NSSize::new(w, h + crop));
        let view: Retained<CheckenWebView> = unsafe { msg_send![CheckenWebView::alloc(mtm), initWithFrame: web_rect, configuration: config] };
        let view: Retained<WKWebView> = Retained::into_super(view);
        view.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
        container.addSubview(&view);
        window.setContentView(Some(&container));
        window.center();
        (window, view)
    }

    /// The open Plaid Link sheet (or window).
    pub struct LinkWindow {
        window: Retained<NSWindow>,
        parent: Option<Retained<NSWindow>>,
        _view: Retained<WKWebView>,
        delegate: Retained<LinkUiDelegate>,
        closed: bool,
    }

    impl LinkWindow {
        /// Opens `url` in a sheet on Checken's window (or a centred window if
        /// there's none). Must be called on the main thread.
        pub fn open(url: &str) -> Option<LinkWindow> {
            let mtm = MainThreadMarker::new()?;
            let config = unsafe { WKWebViewConfiguration::new(mtm) };
            // Plaid's sandbox adds a dark banner (about 140 points) under its
            // panel, so the sheet is taller there, and the empty space at the
            // banner's foot is cropped off. Never taller than the screen.
            let sandbox = url.contains("env=sandbox");
            let (want, crop) = if sandbox { (840.0, 44.0) } else { (720.0, 0.0) };
            let room = NSScreen::mainScreen(mtm).map(|s| s.visibleFrame().size.height - 40.0).unwrap_or(want);
            let height = want.min(room).max(560.0);
            let (window, view) = make_window_cropped(mtm, &config, "Connect a Bank Account", 560.0, height, crop);
            let delegate = LinkUiDelegate::new(mtm);
            unsafe { view.setUIDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
            let nsurl = NSURL::URLWithString(&NSString::from_str(url))?;
            let request = NSURLRequest::requestWithURL(&nsurl);
            unsafe { view.loadRequest(&request) };
            let app = NSApplication::sharedApplication(mtm);
            let parent = app.mainWindow().or_else(|| app.keyWindow());
            if let Some(p) = &parent {
                p.beginSheet_completionHandler(&window, None);
            }
            // Active straight away, with Plaid's page taking the keyboard and
            // mouse-overs, so its buttons and fields answer the first click.
            take_focus(mtm, &window, &view);
            Some(LinkWindow { window, parent, _view: view, delegate, closed: false })
        }

        /// Whether the person still has it open.
        pub fn is_open(&self) -> bool {
            !self.closed && self.window.isVisible()
        }

        pub fn close(&mut self) {
            if self.closed {
                return;
            }
            self.closed = true;
            self.delegate.close_popups();
            match &self.parent {
                Some(p) => p.endSheet(&self.window),
                None => self.window.close(),
            }
            self.window.orderOut(None);
        }
    }

    impl Drop for LinkWindow {
        fn drop(&mut self) {
            self.close();
        }
    }
}

#[cfg(target_os = "macos")]
pub use mac::LinkWindow;

/// Elsewhere Link opens in the browser; there's no window to keep.
#[cfg(not(target_os = "macos"))]
pub struct LinkWindow;

#[cfg(not(target_os = "macos"))]
impl LinkWindow {
    pub fn open(url: &str) -> Option<LinkWindow> {
        let opener = if cfg!(target_os = "windows") { "explorer" } else { "xdg-open" };
        let _ = std::process::Command::new(opener).arg(url).spawn();
        None
    }
    pub fn is_open(&self) -> bool {
        false
    }
    pub fn close(&mut self) {}
}
