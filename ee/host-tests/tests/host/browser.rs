//! A real browser for what only a browser shows: a work's page drawing itself and updating
//! live over its WebSocket. Headless Chrome (or Chromium), driven over the DevTools protocol on a pipe
//! (`--remote-debugging-pipe`: JSON messages ending in a NUL byte, Chrome reading fd 3 and
//! writing fd 4), so the tests need no WebSocket client and no driver binary.

use std::fs::File;
use std::io::{BufRead as _, BufReader, Write as _};
use std::os::fd::{AsRawFd as _, OwnedFd};
use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

pub struct Browser {
    child: Child,
    to: File,
    from: BufReader<File>,
    next: u64,
    /// The session of the page commands go to, once a page is open.
    page: Option<String>,
    /// How long Chrome may take to answer one command.
    patience: Duration,
    _profile: tempfile::TempDir,
}

/// How long Chrome may take to answer one command, as long as the host gets for one request. A
/// Chrome that hangs would otherwise hold its test, and with it the whole suite, forever.
const PATIENCE: Duration = Duration::from_secs(60);

/// Where Chrome is: the macOS apps, or a binary on `PATH` as Linux and CI runners have it.
fn chrome() -> PathBuf {
    let apps = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
    ];
    if let Some(app) = apps.iter().map(PathBuf::from).find(|p| p.exists()) {
        return app;
    }
    let names = [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
    ];
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .flat_map(|dir| names.iter().map(move |n| dir.join(n)))
        .find(|p| p.exists())
        .unwrap_or_else(|| {
            panic!(
                "the browser tests need Google Chrome or Chromium: install it (on macOS in /Applications, elsewhere on PATH)"
            )
        })
}

impl Browser {
    pub fn start() -> Browser {
        let profile = tempfile::tempdir().unwrap();
        let (chrome_reads, to) = std::io::pipe().unwrap();
        let (from, chrome_writes) = std::io::pipe().unwrap();
        let (reads, writes): (OwnedFd, OwnedFd) = (chrome_reads.into(), chrome_writes.into());
        let (reads_fd, writes_fd) = (reads.as_raw_fd(), writes.as_raw_fd());
        let mut cmd = Command::new(chrome());
        cmd.args([
            "--headless=new",
            "--remote-debugging-pipe",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-gpu",
            "--disable-extensions",
            "--hide-scrollbars",
            "--window-size=1100,720",
        ])
        .arg(format!("--user-data-dir={}", profile.path().display()))
        .arg("about:blank")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        // Ubuntu's AppArmor keeps Chrome's sandbox from starting on CI runners.
        #[cfg(target_os = "linux")]
        cmd.arg("--no-sandbox");
        // SAFETY: only dup2, which is async signal safe, runs between fork and exec.
        unsafe {
            cmd.pre_exec(move || {
                if libc::dup2(reads_fd, 3) < 0 || libc::dup2(writes_fd, 4) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = cmd.spawn().unwrap();
        // Chrome holds its ends now; with ours closed, a Chrome that dies ends our reads.
        drop((reads, writes));
        Browser {
            child,
            to: File::from(OwnedFd::from(to)),
            from: BufReader::new(File::from(OwnedFd::from(from))),
            next: 0,
            page: None,
            patience: PATIENCE,
            _profile: profile,
        }
    }

    /// Sends one command, to the page when `on_page`, and waits for its answer, passing over
    /// the events Chrome sends meanwhile.
    fn send(&mut self, method: &str, params: Value, on_page: bool) -> Value {
        let answer = self.call(method, params, on_page);
        assert!(
            answer.is_ok(),
            "{method} failed: {}",
            answer.as_ref().err().unwrap_or(&Value::Null)
        );
        answer.unwrap_or_default()
    }

    /// Sends one command like `send`, and its answer or Chrome's error.
    fn call(&mut self, method: &str, params: Value, on_page: bool) -> Result<Value, Value> {
        self.next += 1;
        let id = self.next;
        let mut message = json!({"id": id, "method": method, "params": params});
        if on_page {
            message["sessionId"] = json!(self.page.clone().expect("a page is open"));
        }
        let mut bytes = message.to_string().into_bytes();
        bytes.push(0);
        self.to.write_all(&bytes).unwrap();
        let until = Instant::now() + self.patience;
        loop {
            let raw = self.message(method, until);
            let answer: Value = serde_json::from_slice(&raw).unwrap();
            if answer["id"] == id {
                return match answer.get("error") {
                    Some(error) => Err(error.clone()),
                    None => Ok(answer["result"].clone()),
                };
            }
        }
    }

    /// The next message Chrome sends, without the NUL byte that ends it. When no whole one came
    /// by `until`, the test fails, naming the `method` that waits for its answer.
    fn message(&mut self, method: &str, until: Instant) -> Vec<u8> {
        let mut raw = Vec::new();
        loop {
            assert!(
                Instant::now() <= until
                    && (!self.from.buffer().is_empty() || readable(self.from.get_ref(), until)),
                "Chrome did not answer {method} within {:?}",
                self.patience
            );
            let came = self.from.fill_buf().unwrap();
            assert!(!came.is_empty(), "Chrome closed its pipe");
            let end = came.iter().position(|&byte| byte == 0);
            raw.extend(came.iter().take(end.unwrap_or(came.len())));
            let used = end.map_or(came.len(), |at| at + 1);
            self.from.consume(used);
            if end.is_some() {
                return raw;
            }
        }
    }

    /// Opens `url` in a fresh page and sends commands to it from now on; the page, to come
    /// back to it with `on`.
    pub fn open(&mut self, url: &str) -> String {
        let target = self.send("Target.createTarget", json!({"url": url}), false);
        let attached = self.send(
            "Target.attachToTarget",
            json!({"targetId": target["targetId"], "flatten": true}),
            false,
        );
        let page = attached["sessionId"].as_str().unwrap().to_owned();
        self.page = Some(page.clone());
        // Reduced motion, as the Playwright tests have it: every animation then ends at once,
        // so a test that measures the page and then acts on it finds things where it measured.
        self.send("Emulation.setEmulatedMedia", media(&[]), true);
        // A new page starts as about:blank, whose document is already complete, and `url`
        // replaces it a moment later, destroying whatever script runs in it then. So wait for
        // the document of `url` itself, asking again when the swap cuts a question short.
        let loaded = json!({
            "expression": "location.href !== 'about:blank' && document.readyState === 'complete'",
            "returnByValue": true,
        });
        let started = Instant::now();
        while self
            .call("Runtime.evaluate", loaded.clone(), true)
            .map_or(true, |r| r["result"]["value"] != json!(true))
        {
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "{url} never loaded: {}",
                self.stands()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        page
    }

    /// How far the page came, for a test that gives up on it: a page still at `about:blank` got no
    /// answer, one that is loading waits for a file it does not list.
    fn stands(&mut self) -> String {
        let far = json!({
            "expression": "JSON.stringify({at: location.href, state: document.readyState, \
                came: performance.getEntriesByType('resource').map((e) => e.name)})",
            "returnByValue": true,
        });
        match self.call("Runtime.evaluate", far, true) {
            Ok(answer) => answer["result"]["value"].to_string(),
            Err(error) => error.to_string(),
        }
    }

    /// Holds a signed in person's session, as `Cookie: <pair>` names it, for every page of `url`
    /// opened from now on.
    pub fn sign_in(&mut self, url: &str, pair: &str) {
        let (name, value) = pair.split_once('=').unwrap();
        let cookie = json!({"name": name, "value": value, "url": url, "httpOnly": true});
        self.send("Storage.setCookies", json!({"cookies": [cookie]}), false);
    }

    /// Sends commands to `page`, one `open` gave, brought to the front, where a person's
    /// keyboard reaches it.
    pub fn on(&mut self, page: &str) {
        self.page = Some(page.to_owned());
        self.send("Page.bringToFront", json!({}), true);
    }

    /// The value of a script run in the page, awaited when it is a promise.
    pub fn eval(&mut self, script: &str) -> Value {
        let params = json!({"expression": script, "returnByValue": true, "awaitPromise": true});
        let result = self.send("Runtime.evaluate", params, true);
        assert!(
            result.get("exceptionDetails").is_none(),
            "{script} threw: {}",
            result["exceptionDetails"]
        );
        result["result"]["value"].clone()
    }

    /// Presses `key` (one character) on the page, as a person on a keyboard does.
    pub fn press(&mut self, key: &str) {
        for kind in ["keyDown", "keyUp"] {
            let mut params = json!({"type": kind, "key": key});
            if kind == "keyDown" {
                params["text"] = json!(key);
            }
            self.send("Input.dispatchKeyEvent", params, true);
        }
    }

    /// Drags the mouse from one point of the page to another, as a person draws with it: a
    /// press, moves on the way, and a release, which the page gets as pointer events.
    pub fn drag(&mut self, from: (f64, f64), to: (f64, f64)) {
        let mouse = |kind: &str, (x, y): (f64, f64), buttons: u32| json!({"type": kind, "x": x, "y": y, "button": "left", "buttons": buttons, "clickCount": 1});
        self.send(
            "Input.dispatchMouseEvent",
            mouse("mouseMoved", from, 0),
            true,
        );
        self.send(
            "Input.dispatchMouseEvent",
            mouse("mousePressed", from, 1),
            true,
        );
        for step in 1..=5 {
            let t = f64::from(step) / 5.0;
            let at = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
            self.send("Input.dispatchMouseEvent", mouse("mouseMoved", at, 1), true);
        }
        self.send(
            "Input.dispatchMouseEvent",
            mouse("mouseReleased", to, 0),
            true,
        );
    }

    /// Types `text` into whatever has focus, as a keyboard would.
    pub fn type_text(&mut self, text: &str) {
        self.send("Input.insertText", json!({"text": text}), true);
    }

    /// Shows the page as a screen `width` wide and `height` high, a phone's when `mobile`, in
    /// the dark scheme when `dark`.
    pub fn view(&mut self, width: u32, height: u32, mobile: bool, dark: bool) {
        let metrics =
            json!({"width": width, "height": height, "deviceScaleFactor": 2, "mobile": mobile});
        self.send("Emulation.setDeviceMetricsOverride", metrics, true);
        let scheme = if dark { "dark" } else { "light" };
        let scheme = json!({"name": "prefers-color-scheme", "value": scheme});
        self.send("Emulation.setEmulatedMedia", media(&[scheme]), true);
    }

    /// The whole page as a PNG.
    pub fn screenshot(&mut self) -> Vec<u8> {
        use base64::Engine as _;
        let params = json!({"format": "png", "captureBeyondViewport": true});
        let shot = self.send("Page.captureScreenshot", params, true);
        base64::engine::general_purpose::STANDARD
            .decode(shot["data"].as_str().unwrap())
            .unwrap()
    }

    /// Waits until the picture on the review's stage is drawn, as a person sees it before they
    /// say it looks right: the page gives a press before that no verdict, and a tab behind
    /// another draws nothing until it comes to the front.
    pub(crate) fn wait_for_picture(&mut self) {
        self.wait_for(
            "(() => { const all = [...document.querySelectorAll('[data-stage] img, [data-stage] video')]; \
             return all.length > 0 && all.every((e) => e.complete || e.readyState >= 2); })()",
        );
        self.eval(
            "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => \
             requestAnimationFrame(() => done(true)))))",
        );
    }

    /// Waits until `script` gives `true` in the page, for at most 20 seconds.
    pub fn wait_for(&mut self, script: &str) {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(20) {
            if self.eval(script) == json!(true) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("{script} never held");
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Waits until `pipe` has something to read, or its other end closed, which the read then says;
/// false when neither came by `until`.
fn readable(pipe: &File, until: Instant) -> bool {
    loop {
        let left = until.saturating_duration_since(Instant::now());
        let mut asked = libc::pollfd {
            fd: pipe.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let wait = i32::try_from(left.as_millis()).unwrap_or(i32::MAX);
        // SAFETY: `asked` is the one entry the count names, and `pipe` stays open meanwhile.
        match unsafe { libc::poll(&raw mut asked, 1, wait) } {
            0 => return false,
            1.. => return true,
            _ => {
                let error = std::io::Error::last_os_error();
                assert_eq!(error.kind(), std::io::ErrorKind::Interrupted, "{error}");
            }
        }
    }
}

/// A Chrome that hangs fails its test with the command it did not answer.
pub(crate) fn a_browser_that_never_answers_fails_its_test() {
    let mut browser = Browser::start();
    browser.send("Browser.getVersion", json!({}), false);
    let id = i32::try_from(browser.child.id()).unwrap();
    // SAFETY: a signal to the Chrome this test started and still holds; stopped, it reads and
    // writes nothing, and the kill when it is dropped still ends it.
    let paused = unsafe { libc::kill(id, libc::SIGSTOP) };
    assert_eq!(paused, 0, "Chrome was not paused");
    browser.patience = Duration::from_secs(1);
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        browser.send("Browser.getVersion", json!({}), false)
    }))
    .unwrap_err();
    assert_eq!(
        failed.downcast_ref::<String>().map(String::as_str),
        Some("Chrome did not answer Browser.getVersion within 1s"),
        "the error names the command that got no answer"
    );
}

/// What `Emulation.setEmulatedMedia` sets: reduced motion and `more`. Each call replaces the
/// features before it, so every call names reduced motion.
fn media(more: &[Value]) -> Value {
    let mut features = vec![json!({"name": "prefers-reduced-motion", "value": "reduce"})];
    features.extend_from_slice(more);
    json!({"features": features})
}
