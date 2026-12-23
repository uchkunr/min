use std::thread;

use tao::event_loop::EventLoopProxy;

use crate::platform::AppEvent;

/// Fetches live Google autocomplete suggestions on a background thread.
/// Uses native WinHTTP on Windows so zero extra HTTP/TLS crates are needed.
pub fn fetch_async(seq: u64, query: String, is_overlay: bool, proxy: EventLoopProxy<AppEvent>) {
    let trimmed = query.trim().to_string();
    if trimmed.is_empty() {
        return;
    }

    thread::spawn(move || {
        let items = fetch_google_suggestions(&trimmed);
        let _ = proxy.send_event(AppEvent::SuggestionsReady {
            seq,
            is_overlay,
            query: trimmed,
            items,
        });
    });
}

#[cfg(windows)]
fn fetch_google_suggestions(query: &str) -> Vec<String> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
        WinHttpQueryDataAvailable, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
        WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE,
    };

    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    let path = HSTRING::from(format!("/complete/search?client=firefox&q={encoded}"));
    let agent = HSTRING::from("min-browser/0.1");
    let host = HSTRING::from("suggestqueries.google.com");
    let verb = HSTRING::from("GET");

    let mut body = Vec::with_capacity(1024);

    unsafe {
        let session = WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return Vec::new();
        }

        let _ = WinHttpSetTimeouts(session, 1500, 1500, 1500, 2000);

        let connect = WinHttpConnect(session, PCWSTR(host.as_ptr()), 443, 0);
        if connect.is_null() {
            let _ = WinHttpCloseHandle(session);
            return Vec::new();
        }

        let request = WinHttpOpenRequest(
            connect,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if request.is_null() {
            let _ = WinHttpCloseHandle(connect);
            let _ = WinHttpCloseHandle(session);
            return Vec::new();
        }

        let ok = WinHttpSendRequest(request, None, None, 0, 0, 0).is_ok()
            && WinHttpReceiveResponse(request, std::ptr::null_mut()).is_ok();

        if ok {
            let mut available: u32 = 0;
            while WinHttpQueryDataAvailable(request, &mut available).is_ok() && available > 0 {
                let to_read = available.min(4096);
                let mut buf = vec![0u8; to_read as usize];
                let mut read: u32 = 0;
                if WinHttpReadData(
                    request,
                    buf.as_mut_ptr() as *mut _,
                    to_read,
                    &mut read,
                )
                .is_err()
                    || read == 0
                {
                    break;
                }
                buf.truncate(read as usize);
                body.extend_from_slice(&buf);
                if body.len() > 32 * 1024 {
                    break;
                }
            }
        }

        let _ = WinHttpCloseHandle(request);
        let _ = WinHttpCloseHandle(connect);
        let _ = WinHttpCloseHandle(session);
    }

    parse_google_suggestions(&body)
}

#[cfg(not(windows))]
fn fetch_google_suggestions(query: &str) -> Vec<String> {
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    let url = format!("https://suggestqueries.google.com/complete/search?client=firefox&q={encoded}");
    let Ok(output) = std::process::Command::new("curl")
        .args(["--silent", "--fail", "--max-time", "2", &url])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    parse_google_suggestions(&output.stdout)
}

fn parse_google_suggestions(bytes: &[u8]) -> Vec<String> {
    // Response format: ["query", ["suggestion 1", "suggestion 2", ...], ...]
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return Vec::new();
    };
    let Some(arr) = val.get(1).and_then(serde_json::Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(5)
        .map(str::to_string)
        .collect()
}
