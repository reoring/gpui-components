//! A document is a single in-memory response, never a directory or a browser session.

/// Grants for one document. By default neither scripts nor remote resources are allowed.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Permissions {
    /// Run inline scripts and event handlers. External scripts also need `network`.
    pub javascript: bool,
    /// Load HTTPS images, fonts and stylesheets, plus HTTPS scripts if JavaScript is enabled.
    pub network: bool,
}

#[cfg(gc_native_webview)]
pub(crate) use native::{Load, builder};

#[cfg(gc_native_webview)]
mod native {
    use std::borrow::Cow;
    use std::cell::Cell;
    use std::rc::Rc;
    use std::sync::Arc;

    #[cfg(target_os = "macos")]
    use wry::WebViewBuilderExtDarwin;
    #[cfg(target_os = "windows")]
    use wry::WebViewBuilderExtWindows;
    use wry::http::{Method, Request, Response, StatusCode, Uri};
    use wry::{NewWindowResponse, WebViewAttributes, WebViewBuilder};

    use super::Permissions;

    const SCHEME: &str = "gcwebview";
    const ROOT: &str = "gcwebview://localhost/";
    const WEBVIEW2_ROOT: &str = "https://gcwebview.localhost/";

    #[derive(Default)]
    pub(crate) struct Load {
        served: Cell<bool>,
        committed: Cell<bool>,
        pub(crate) retired: Cell<bool>,
    }

    impl Load {
        // Wry reports Started when the main frame commits. Later load events
        // see the page's live location, which a viewer may already have changed
        // using history.replaceState. Such changes aren't new navigations.
        pub(crate) fn page_event(
            &self,
            event: wry::PageLoadEvent,
            url: &str,
        ) -> Option<crate::Status> {
            if self.retired.get() || self.committed.get() {
                return None;
            }
            if self.served.get() && self.permits(url) {
                self.committed.set(true);
                Some(crate::Status::Ready)
            } else if matches!(event, wry::PageLoadEvent::Finished) {
                Some(crate::Status::Failed(
                    "The HTML document did not load".into(),
                ))
            } else {
                None
            }
        }

        fn permits(&self, url: &str) -> bool {
            if self.retired.get() {
                url == "about:blank"
            } else {
                allow_navigation(url, cfg!(target_os = "windows"))
            }
        }
    }

    pub(crate) fn builder<'a>(
        source: Arc<String>,
        permissions: Permissions,
        load: Rc<Load>,
        #[cfg(target_os = "windows")] context: &'a mut wry::WebContext,
    ) -> WebViewBuilder<'a> {
        let builder = WebViewBuilder::new_with_attributes(WebViewAttributes {
            #[cfg(target_os = "windows")]
            context: Some(context),
            javascript_disabled: !permissions.javascript,
            incognito: true,
            autoplay: false,
            devtools: false,
            // On WKWebView *any* download delegate lets a download start before it can
            // veto the destination. Without one Wry cancels the action immediately.
            download_started_handler: None,
            ..Default::default()
        })
        .with_drag_drop_handler(|_| true)
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_navigation_handler({
            let load = load.clone();
            move |url| load.permits(&url)
        })
        .with_custom_protocol(SCHEME.into(), move |_, request| {
            let response = respond(&request, &source, permissions);
            if response.status().is_success() {
                load.served.set(true);
            }
            response
        })
        .with_url(ROOT);

        #[cfg(target_os = "macos")]
        let builder = builder.with_allow_link_preview(false);
        #[cfg(not(target_os = "macos"))]
        let builder = builder.with_download_started_handler(|_, _| false);
        #[cfg(target_os = "windows")]
        let builder = builder
            .with_https_scheme(true)
            .with_default_context_menus(false)
            .with_browser_accelerator_keys(false);

        if permissions.javascript {
            // ICE traffic isn't governed by CSP connect-src. Neither grant includes
            // peer connections. Run before document scripts, without modifying the HTML.
            builder.with_initialization_script_for_main_only(
                "for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection']) {\
                    Object.defineProperty(window, name, {value: undefined, writable: false, configurable: false});\
                }",
                false,
            )
        } else {
            builder
        }
    }

    fn allow_navigation(url: &str, webview2: bool) -> bool {
        // Wry translates the URL before WebView2's NavigationStarting callback, but
        // converts it back before invoking the protocol handler. Never allow the
        // HTTPS alias on WebKit, where it would be a real network request.
        let root = if webview2 { WEBVIEW2_ROOT } else { ROOT };
        url == root
            || url
                .strip_prefix(root)
                .is_some_and(|tail| tail.starts_with('#'))
    }

    fn respond(
        request: &Request<Vec<u8>>,
        source: &str,
        permissions: Permissions,
    ) -> Response<Cow<'static, [u8]>> {
        let (status, body) =
            if request.method() == Method::GET && request.uri() == &Uri::from_static(ROOT) {
                // Wry needs a 'static Cow. Only materialize an owned payload on a root GET.
                (StatusCode::OK, source.as_bytes().to_vec())
            } else {
                (StatusCode::NOT_FOUND, Vec::new())
            };
        Response::builder()
            .status(status)
            .header("content-type", "text/html; charset=utf-8")
            .header("content-security-policy", policy(permissions))
            .header("cache-control", "no-store")
            .header("referrer-policy", "no-referrer")
            .header("x-content-type-options", "nosniff")
            .header("x-dns-prefetch-control", "off")
            .header(
                "permissions-policy",
                "camera=(), microphone=(), display-capture=(), geolocation=(), payment=(), \
                 clipboard-read=(), clipboard-write=(), usb=(), serial=(), hid=(), midi=(), \
                 fullscreen=(), web-share=(), local-fonts=(), storage-access=()",
            )
            .body(Cow::Owned(body))
            .expect("document headers contain only fixed ASCII values")
    }

    fn policy(permissions: Permissions) -> String {
        // Keep an opaque origin even with scripts. Workers otherwise fall back to script-src.
        let https = if permissions.network { " https:" } else { "" };
        let scripts = if permissions.javascript {
            "sandbox allow-scripts; script-src 'unsafe-inline'"
        } else {
            "sandbox; script-src 'none'"
        };
        let remote_scripts = if permissions.javascript { https } else { "" };
        format!(
            "default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'; \
             child-src 'none'; worker-src 'none'; connect-src 'none'; \
             style-src 'unsafe-inline'{https}; img-src data:{https}; font-src data:{https}; \
             {scripts}{remote_scripts}"
        )
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn root_preserves_the_doctype_unicode_and_script_integrity() {
            let source = r#"<!doctype html><meta charset="utf-8"><style>main{display:grid}</style>
<main>文書<svg></svg></main><script src="https://cdn.invalid/lib.js" integrity="sha384-abc" crossorigin="anonymous"></script>"#;
            let request = Request::get(ROOT).body(Vec::new()).unwrap();
            let response = respond(&request, source, Permissions::default());
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(response.body().as_ref(), source.as_bytes());
            assert_eq!(
                response.headers()["content-type"],
                "text/html; charset=utf-8"
            );
            assert_eq!(response.headers()["cache-control"], "no-store");
            assert_eq!(response.headers()["referrer-policy"], "no-referrer");
        }

        #[test]
        fn only_a_root_get_can_read_the_document() {
            for (method, url) in [
                (Method::POST, ROOT),
                (Method::GET, "gcwebview://localhost/?"),
                (Method::GET, "gcwebview://localhost/?name=note"),
                (Method::GET, "gcwebview://localhost/other.html"),
                (Method::GET, "gcwebview://localhost/%2e%2e/private"),
                (Method::GET, "gcwebview://localhost:8080/"),
                (Method::GET, "gcwebview://user@localhost/"),
                (Method::GET, "gcwebview://other/"),
                (Method::GET, WEBVIEW2_ROOT),
            ] {
                let request = Request::builder()
                    .method(method)
                    .uri(url)
                    .body(Vec::new())
                    .unwrap();
                let response = respond(&request, "private", Permissions::default());
                assert_eq!(response.status(), StatusCode::NOT_FOUND, "{url}");
                assert!(response.body().is_empty());
            }
        }

        #[test]
        fn navigation_uses_only_the_platforms_own_origin_and_fragments() {
            for (windows, root, other) in
                [(true, WEBVIEW2_ROOT, ROOT), (false, ROOT, WEBVIEW2_ROOT)]
            {
                assert!(allow_navigation(root, windows));
                assert!(allow_navigation(&format!("{root}#part?one"), windows));
                assert!(!allow_navigation("about:blank", windows));
                assert!(!allow_navigation(other, windows));
                for suffix in ["?", "?q=x#part", "file.html", "%23part", "/other"] {
                    assert!(!allow_navigation(&format!("{root}{suffix}"), windows));
                }
                for url in [
                    "http://gcwebview.localhost/",
                    "https://gcwebview.localhost.invalid/",
                    "https://gcwebview.localhost@other.invalid/",
                    "https://cdn.invalid/script.js",
                    "about:blank#part",
                    "file:///private",
                    "data:text/html,test",
                    "javascript:alert(1)",
                    "mailto:user@example.invalid",
                ] {
                    assert!(!allow_navigation(url, windows), "{url}");
                }
            }
        }

        #[test]
        fn only_a_served_document_can_be_ready_and_blank_is_only_for_teardown() {
            let state = Load::default();
            let root = if cfg!(target_os = "windows") {
                WEBVIEW2_ROOT
            } else {
                ROOT
            };
            assert!(!state.permits("about:blank"));
            use wry::PageLoadEvent::{Finished, Started};
            assert!(matches!(
                state.page_event(Finished, root),
                Some(crate::Status::Failed(_))
            ));
            state.served.set(true);
            assert_eq!(state.page_event(Started, root), Some(crate::Status::Ready));
            let location = format!("{root}?view=transcript");
            assert!(!state.permits(&location));
            assert_eq!(state.page_event(Finished, &location), None);
            state.retired.set(true);
            assert!(state.permits("about:blank"));
            assert!(!state.permits(root));
        }

        fn directive<'a>(csp: &'a str, name: &str) -> &'a str {
            csp.split(';')
                .map(str::trim)
                .find_map(|rule| {
                    let (key, value) = rule.split_once(' ').unwrap_or((rule, ""));
                    (key == name).then_some(value)
                })
                .unwrap_or_else(|| panic!("missing {name}"))
        }

        #[test]
        fn grants_are_independent_and_never_restore_origin_or_active_connections() {
            let request = Request::get(ROOT).body(Vec::new()).unwrap();
            for (permissions, sandbox, scripts, remote) in [
                (Permissions::default(), "", "'none'", false),
                (
                    Permissions {
                        javascript: true,
                        network: false,
                    },
                    "allow-scripts",
                    "'unsafe-inline'",
                    false,
                ),
                (
                    Permissions {
                        javascript: false,
                        network: true,
                    },
                    "",
                    "'none'",
                    true,
                ),
                (
                    Permissions {
                        javascript: true,
                        network: true,
                    },
                    "allow-scripts",
                    "'unsafe-inline' https:",
                    true,
                ),
            ] {
                let response = respond(&request, "", permissions);
                let csp = response.headers()["content-security-policy"]
                    .to_str()
                    .unwrap();
                for name in [
                    "default-src",
                    "base-uri",
                    "form-action",
                    "child-src",
                    "worker-src",
                    "connect-src",
                ] {
                    assert_eq!(directive(csp, name), "'none'", "{name}");
                }
                assert_eq!(directive(csp, "sandbox"), sandbox);
                assert_eq!(directive(csp, "script-src"), scripts);
                let styles = if remote {
                    "'unsafe-inline' https:"
                } else {
                    "'unsafe-inline'"
                };
                let assets = if remote { "data: https:" } else { "data:" };
                assert_eq!(directive(csp, "style-src"), styles);
                assert_eq!(directive(csp, "img-src"), assets);
                assert_eq!(directive(csp, "font-src"), assets);
            }
        }
    }
}
