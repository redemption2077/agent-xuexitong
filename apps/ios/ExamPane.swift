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
    private var taskURL: String?
    // No redirects, user-selected hosts or extra parameters. Match task_page in Rust.
    static func isTaskURL(_ text: String) -> Bool {
        let action = "(?:ForAnswer|AndAnsDetail)"
        let page = "(?:stu/taskDetailStu\(action)|notGroup/taskDetailStu\(action)NotGroup)"
        let path = "https://mobilelearn[.]chaoxing[.]com/page/(?:renwu/\(page)|renwuNew/\(page)_new)"
        let query = #"\?activeId=[0-9]{1,24}&courseId=[0-9]{1,24}&classId=[0-9]{1,24}&fid=[0-9]{1,24}&returnType=3"#
        return text.range(of: path + query, options: .regularExpression) == text.startIndex..<text.endIndex
    }
    private func taskCurrent(_ job: [String: Any]) -> Bool {
        guard let deadline = job["deadline"] as? NSNumber else { return false }
        return Date().timeIntervalSince1970 < deadline.doubleValue
    }
    private func matchesPage(_ url: URL) -> Bool {
        if let taskURL { return url.absoluteString == taskURL }
        return isExamURL(url)
    }
    private let account = "https://passport2.chaoxing.com/mooc/accountManage"
    private let list = "https://mooc1-api.chaoxing.com/exam-ans/exam/test/examcode/examlist"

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
                  (purpose == "exam" && target == list) ||
                  (purpose == "group" && Self.isTaskURL(target) && taskCurrent(job) && job["script"] == nil)
            else { reply(job, ["failed_before_open": true]); return }
            launch(job, window: window, task: purpose == "group" ? target : nil)
        } else if kind == "evaluate", window == active, purpose == stage, pending == nil, let pane = exam,
                  let url = pane.url, matchesPage(url), let script = job["script"] as? String {
            if taskURL != nil && (pane.isHidden || parent?.presentedViewController != nil) {
                reply(job, ["result": "blocked"]); return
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

    private func launch(_ job: [String: Any], window: String, task: String?) {
        guard let root = parent?.view, let client else { reply(job, ["failed_before_open": true]); return }
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        let pane = WKWebView(frame: .zero, configuration: config)
        pane.navigationDelegate = self
        pane.uiDelegate = self
        self.exam = pane
        self.active = window
        self.taskURL = task
        self.pending = job
        stage = "account"
        let toggle = UIButton(type: .system)
        toggle.setTitle("返回客户端", for: .normal)
        toggle.addTarget(self, action: #selector(switchPane), for: .touchUpInside)
        self.toggle = toggle
        let close = UIButton(type: .system)
        close.setTitle(task == nil ? "关闭考试窗口" : "关闭分组任务", for: .normal)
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
        let sites = task == nil ? ["mooc1.chaoxing.com","mooc1-api.chaoxing.com"] : ["mobilelearn.chaoxing.com"]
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
        DispatchQueue.main.asyncAfter(deadline: .now()+50) { [weak self] in
            guard let self, self.active == window, self.pending != nil else { return }
            self.abortBeforeEntry()
        }
    }

    private func isExamURL(_ url: URL) -> Bool {
        guard let host = url.host, url.scheme == "https", url.user == nil, url.password == nil, url.port == nil else { return false }
        return ["mooc1-api.chaoxing.com","mooc1.chaoxing.com"].contains(host) && url.path.hasPrefix("/exam-ans/")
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
        guard let taskURL, response.isForMainFrame else { decisionHandler(.allow); return }
        let expected = stage == "account" ? account : taskURL
        guard let http = response.response as? HTTPURLResponse,
              (200..<300).contains(http.statusCode), http.url?.absoluteString == expected else {
            decisionHandler(.cancel)
            if pending != nil { abortBeforeEntry() }
            return
        }
        decisionHandler(.allow)
    }
    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!,
                 withError error: Error) {
        if webView === exam && taskURL != nil && pending != nil { abortBeforeEntry() }
    }
    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        if webView === exam && taskURL != nil && pending != nil { abortBeforeEntry() }
    }
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        guard webView === exam, let job = pending else { return }
        let window = active
        if stage == "account", webView.url?.absoluteString == account {
            stage = "verify"
            webView.evaluateJavaScript("document.querySelector('#uid')?.textContent.trim()") { [weak self] value, _ in
                guard let self, self.active == window, self.pending != nil else { return }
                guard webView.url?.absoluteString == self.account,
                      let id = value as? String, !id.isEmpty, id == job["uid"] as? String,
                      self.taskURL == nil || self.taskCurrent(job),
                      let target = URL(string: self.taskURL ?? self.list)
                else { self.abortBeforeEntry(); return }
                self.stage = self.taskURL == nil ? "list" : "task"
                webView.load(URLRequest(url: target))
            }
        } else if stage == "task", let taskURL, webView.url?.absoluteString == taskURL {
            stage = "group"
            pending = nil
            reply(job, ["opened": true])
        } else if stage == "list", let url = webView.url, isExamURL(url),
                  url.path == URL(string: list)?.path, let script = job["script"] as? String {
            stage = "exam"
            pending = nil
            webView.evaluateJavaScript(script) { [weak self] value, _ in
                guard let self, self.active == window else { return }
                if let result = value as? [String: Any], result["clicked"] as? Bool == false {
                    self.reply(job, ["failed_before_open":true]); self.dismiss()
                } else { self.reply(job, ["clicked":true]) }
            }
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
        let label = taskURL == nil ? "查看官方试卷" : "查看官方任务"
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
        let title = taskURL == nil ? "关闭考试窗口？" : "关闭分组任务？"
        let message = taskURL == nil ? "关闭不会替你保存或交卷，平台倒计时可能继续。请先核对考试记录。" :
            "关闭不会替你提交，未保存的内容可能丢失。请先核对本人和小组的提交记录。"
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
        taskURL = nil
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
