import UIKit
import WebKit

/// A separate, temporary official site view. The course UI has no access to this
/// view's cookie jar, page objects, or native request queue.
final class ExamPane: NSObject, WKNavigationDelegate, WKUIDelegate {
    private weak var parent: UIViewController?
    private weak var client: WKWebView?
    private var exam: WKWebView?
    private var strip: UIStackView?
    private var toggle: UIButton?
    private var active = ""
    private var pending: [String: Any]?
    private var timer: Timer?
    private var stage = ""
    private var busy = false
    private var page: OfficialPage?
    private let account = OfficialPage.account
    private let list = OfficialPage.list
    private func taskCurrent(_ job: [String: Any]) -> Bool {
        guard let deadline = job["deadline"] as? NSNumber else { return false }
        return Date().timeIntervalSince1970 < deadline.doubleValue
    }
    private func matchesPage(_ url: URL) -> Bool {
        page?.allows(url) == true
    }
    init(parent: UIViewController, client: WKWebView) {
        self.parent = parent
        self.client = client
        super.init()
        timer = Timer.scheduledTimer(withTimeInterval: 0.32, repeats: true) { [weak self] _ in
            self?.poll()
        }
    }
    deinit { timer?.invalidate() }

    private func post(_ dict: [String: Any]) {
        guard JSONSerialization.isValidJSONObject(dict),
              let raw = try? JSONSerialization.data(withJSONObject: dict),
              let text = String(data: raw, encoding: .utf8) else { return }
        text.withCString { axxt_exam_deliver($0) }
    }
    private func reply(_ job: [String: Any], _ result: [String: Any]) {
        guard let id = job["id"] as? String, let window = job["window"] as? String else { return }
        post(["id": id, "window": window, "result": result])
    }

    private func poll() {
        guard UIApplication.shared.applicationState == .active,
              !busy, let ptr = axxt_exam_fetch() else { return }
        defer { axxt_exam_free(ptr) }
        guard let d = String(cString: ptr).data(using: .utf8),
              let job = try? JSONSerialization.jsonObject(with: d) as? [String: Any],
              let window = job["window"] as? String, let kind = job["kind"] as? String,
              let purpose = job["purpose"] as? String else { return }
        if kind == "launch" {
            guard active.isEmpty, job["account"] as? String == account, let target = job["url"] as? String,
                  let launchPage = OfficialPage(purpose, target),
                  purpose == "exam" || (taskCurrent(job) && job["script"] == nil)
            else { reply(job, ["failed_before_open": true]); return }
            launch(job, window: window, target: launchPage)
        } else if kind == "close", window == active, purpose == page?.purpose, page?.closable == true {
            dismiss()
        } else if kind == "navigate", window == active, purpose == "study", stage == purpose, pending == nil,
                  let text = job["url"] as? String, let next = page?.nextCard(text),
                  let target = URL(string: text), let pane = exam {
            guard parent?.presentedViewController == nil else { reply(job, ["hidden": true]); return }
            if pane.isHidden { switchPane() }
            page = next
            pending = job
            stage = "task"
            pane.load(URLRequest(url: target))
            launchTimeout(window: window, job: job, seconds: 22)
        } else if kind == "evaluate", window == active, purpose == stage, pending == nil, let pane = exam,
                  page?.scripted == true, let url = pane.url, matchesPage(url), let script = job["script"] as? String {
            if purpose != "exam" && (pane.isHidden || parent?.presentedViewController != nil) {
                reply(job, ["result": "blocked", "hidden": true]); return
            }
            busy = true
            pane.callAsyncJavaScript("return await (\(script))", arguments: [:], in: nil, in: .page) { [weak self] result in
                guard let self, self.active == window else { return }
                self.busy = false
                if case let .success(value) = result, let obj = value as? [String: Any] {
                    self.reply(job, obj)
                } else { self.reply(job, ["code": "OFFICIAL_REQUIRED"]) }
            }
        } else { reply(job, ["code": "OFFICIAL_REQUIRED"]) }
    }

    private func launch(_ job: [String: Any], window: String, target: OfficialPage) {
        guard let root = parent?.view, let client else { reply(job, ["failed_before_open": true]); return }
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        if ["study","live"].contains(target.purpose) {
            config.allowsInlineMediaPlayback = true
            config.allowsPictureInPictureMediaPlayback = false
        }
        let pane = WKWebView(frame: .zero, configuration: config)
        // Never flash the account-verification page before identity is known.
        pane.isHidden = true
        pane.navigationDelegate = self
        pane.uiDelegate = self
        self.exam = pane
        self.active = window
        self.page = target
        self.pending = job
        stage = "account"
        let toggle = UIButton(type: .system)
        toggle.setTitle("正在核对账号…", for: .normal)
        toggle.isEnabled = false
        toggle.addTarget(self, action: #selector(switchPane), for: .touchUpInside)
        self.toggle = toggle
        let close = UIButton(type: .system)
        close.setTitle("关闭" + target.name, for: .normal)
        close.addTarget(self, action: #selector(closePressed), for: .touchUpInside)
        let strip = UIStackView(arrangedSubviews: [toggle, close])
        strip.distribution = .fillEqually
        strip.backgroundColor = .systemBackground
        self.strip = strip
        root.addSubview(pane)
        root.addSubview(strip)
        pane.translatesAutoresizingMaskIntoConstraints = false
        strip.translatesAutoresizingMaskIntoConstraints = false
        let safe = root.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            strip.topAnchor.constraint(equalTo: safe.topAnchor),
            strip.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            strip.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            strip.heightAnchor.constraint(equalToConstant: 48),
            pane.topAnchor.constraint(equalTo: strip.bottomAnchor),
            pane.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            pane.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            pane.bottomAnchor.constraint(equalTo: safe.bottomAnchor)
        ])
        client.isHidden = true
        let group = DispatchGroup()
        let jar = config.websiteDataStore.httpCookieStore
        let sites = target.sites
        for c in job["cookies"] as? [[String: Any]] ?? [] {
            guard let name = c["name"] as? String, let value = c["value"] as? String,
                  let host = c["domain"] as? String, let path = c["path"] as? String else { continue }
            let domain = host.trimmingCharacters(in: CharacterSet(charactersIn: "."))
            guard domain == "chaoxing.com" || domain == "passport2.chaoxing.com" || sites.contains(domain) else { continue }
            var props: [HTTPCookiePropertyKey: Any] = [
                .domain: (c["hostOnly"] as? Bool == true ? domain : "." + domain),
                .path: path, .name: name, .value: value, .secure: "TRUE",
                .originURL: "https://\(domain)/"
            ]
            if let expires = c["expires"] as? NSNumber, expires.doubleValue > 0 {
                props[.expires] = Date(timeIntervalSince1970: expires.doubleValue)
            }
            let cookie: HTTPCookie?
            if c["httpOnly"] as? Bool == true, let url = URL(string: "https://\(domain)/") {
                let suffix = c["hostOnly"] as? Bool == true ? "" : "; Domain=.\(domain)"
                cookie = HTTPCookie.cookies(withResponseHeaderFields: ["Set-Cookie":"\(name)=\(value); Path=\(path); Secure; HttpOnly\(suffix)"], for: url).first
            } else { cookie = HTTPCookie(properties: props) }
            if let cookie { group.enter(); jar.setCookie(cookie) { group.leave() } }
        }
        group.notify(queue: .main) { [weak self] in
            guard let self, self.active == window else { return }
            self.pending?.removeValue(forKey: "cookies")
            pane.load(URLRequest(url: URL(string: self.account)!))
        }
        launchTimeout(window: window, job: job, seconds: 50)
    }
    private func launchTimeout(window: String, job: [String: Any], seconds: TimeInterval) {
        guard let request = job["id"] as? String else { return }
        DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { [weak self] in
            guard let self, self.active == window, self.pending?["id"] as? String == request else { return }
            self.abortBeforeEntry()
        }
    }
    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        guard webView === exam, let url = action.request.url else { decisionHandler(.cancel); return }
        if action.targetFrame?.isMainFrame == false { decisionHandler(.allow); return }
        if (stage == "account" && url.absoluteString == account) ||
           (stage != "account" && stage != "verify" && matchesPage(url)) {
            if action.targetFrame == nil { webView.load(action.request); decisionHandler(.cancel) }
            else { decisionHandler(.allow) }
        } else {
            decisionHandler(.cancel)
            if pending != nil { abortBeforeEntry() }
        }
    }
    func webView(_ webView: WKWebView, decidePolicyFor response: WKNavigationResponse,
                 decisionHandler: @escaping (WKNavigationResponsePolicy) -> Void) {
        guard webView === exam else { decisionHandler(.cancel); return }
        guard page?.purpose != "exam", response.isForMainFrame else { decisionHandler(.allow); return }
        guard let http = response.response as? HTTPURLResponse, let url = http.url,
              (200..<300).contains(http.statusCode),
              (stage == "account" ? url.absoluteString == account : matchesPage(url)) else {
            decisionHandler(.cancel)
            if pending != nil { abortBeforeEntry() }
            return
        }
        decisionHandler(.allow)
    }
    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!,
                 withError error: Error) {
        if webView === exam && page?.purpose != "exam" && pending != nil { abortBeforeEntry() }
    }
    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        if webView === exam && page?.purpose != "exam" && pending != nil { abortBeforeEntry() }
    }
    private func reveal() {
        guard toggle?.isEnabled == false else { return }
        exam?.isHidden = false
        toggle?.isEnabled = true
        toggle?.setTitle("返回客户端", for: .normal)
    }
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        guard webView === exam, let job = pending else { return }
        let window = active
        if stage == "account", webView.url?.absoluteString == account {
            stage = "verify"
            webView.evaluateJavaScript("document.querySelectorAll('#uid').length===1 && document.querySelector('#uid').textContent.trim()") { [weak self] value, _ in
                guard let self, self.active == window, self.pending != nil else { return }
                guard webView.url?.absoluteString == self.account,
                      let id = value as? String, !id.isEmpty, id == job["uid"] as? String,
                      let page = self.page, page.purpose == "exam" || self.taskCurrent(job),
                      let target = URL(string: page.address)
                else { self.abortBeforeEntry(); return }
                if page.purpose == "profile" {
                    self.stage = "profile"
                    self.pending = nil
                    self.reveal()
                    if let end = job["deadline"] as? NSNumber {
                        let delay = max(0, end.doubleValue - Date().timeIntervalSince1970)
                        DispatchQueue.main.asyncAfter(deadline: .now()+delay) { [weak self] in
                            if self?.active == window { self?.dismiss() }
                        }
                    }
                    self.reply(job, ["opened": true])
                    return
                }
                self.toggle?.setTitle("正在打开页面…", for: .normal)
                self.stage = page.purpose == "exam" ? "list" : "task"
                webView.load(URLRequest(url: target))
            }
        } else if stage == "task", let page, let url = webView.url, page.allows(url) {
            stage = page.purpose
            pending = nil
            reveal()
            reply(job, ["opened": true])
        } else if page?.purpose == "exam", let url = webView.url, matchesPage(url),
                  url.path == URL(string: list)?.path {
            if stage == "locating" {
                // A fast location change can finish before its callback.
                stage = "filterLoaded"
            } else if stage == "list" || stage == "filtered" {
                selectExam(webView, job: job, filtered: stage == "filtered")
            }
        }
    }
    private func selectExam(_ pane: WKWebView, job: [String: Any], filtered: Bool) {
        guard let script = job[filtered ? "filtered_script" : "script"] as? String,
              let url = pane.url, matchesPage(url), url.path == URL(string: list)?.path
        else { abortBeforeEntry(); return }
        let window = active
        stage = filtered ? "entering" : "locating"
        reveal()
        pane.evaluateJavaScript(script) { [weak self] value, _ in
            guard let self, self.active == window, self.exam === pane, self.pending != nil else { return }
            let result = value as? [String: Any]
            if !filtered, result?["searching"] as? Bool == true {
                if self.stage == "filterLoaded" { self.selectExam(pane, job: job, filtered: true) }
                else { self.stage = "filtered" }
                return
            }
            if result?["clicked"] as? Bool == false { self.abortBeforeEntry(); return }
            self.stage = "exam"
            self.pending = nil
            // A lost reply during navigation does not prove a click.
            self.reply(job, ["clicked": result?["clicked"] as? Bool == true])
        }
    }
    private func abortBeforeEntry() {
        if let job = pending {
            reply(job, stage == "task" ? ["code":"OFFICIAL_REQUIRED"] : ["failed_before_open":true])
        }
        dismiss()
    }
    @objc private func switchPane() {
        guard let exam else { return }
        exam.isHidden.toggle()
        client?.isHidden = !exam.isHidden
        if exam.isHidden && page?.purpose == "study" { exam.pauseAllMediaPlayback() }
        let label = page?.purpose == "exam" ? "查看官方试卷" : "查看" + (page?.name ?? "官方任务")
        toggle?.setTitle(exam.isHidden ? label : "返回客户端", for: .normal)
        layout()
    }
    func layout() {
        guard let client, let root = parent?.view else { return }
        let top = strip == nil ? 0 : root.safeAreaInsets.top + 48
        client.frame = root.bounds.inset(by: UIEdgeInsets(top:top,left:0,bottom:0,right:0))
    }
    @objc private func closePressed() {
        let window = active
        guard let page else { return }
        let title = "关闭" + page.name + "？"
        let message = page.warning
        let dialog = UIAlertController(title:title, message:message, preferredStyle:.alert)
        dialog.addAction(UIAlertAction(title:"返回",style:.cancel))
        dialog.addAction(UIAlertAction(title:"关闭窗口",style:.destructive) { [weak self] _ in
            if self?.active == window { self?.dismiss() }
        })
        parent?.present(dialog,animated:true)
    }
    private func dismiss() {
        if !active.isEmpty { post(["event":"closed","window":active]) }
        active = ""
        page = nil
        pending = nil
        busy = false
        stage = ""
        exam?.stopLoading()
        exam?.removeFromSuperview()
        exam = nil
        strip?.removeFromSuperview()
        strip = nil
        toggle = nil
        client?.isHidden = false
        layout()
    }
    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        if webView === exam { dismiss() }
    }
}
