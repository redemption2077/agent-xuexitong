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
              let window = job["window"] as? String, let kind = job["kind"] as? String else { return }
        if kind == "launch" {
            guard active.isEmpty, job["url"] as? String == list, job["account"] as? String == account else {
                reply(job, ["failed_before_open": true]); return
            }
            launch(job, window: window)
        } else if kind == "evaluate", window == active, let pane = exam,
                  let url = pane.url, isExamURL(url), let script = job["script"] as? String {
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

    private func launch(_ job: [String: Any], window: String) {
        guard let root = parent?.view, let client else { reply(job, ["failed_before_open": true]); return }
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        let pane = WKWebView(frame: .zero, configuration: config)
        pane.navigationDelegate = self
        pane.uiDelegate = self
        self.exam = pane
        self.active = window
        self.pending = job
        stage = "account"
        let toggle = UIButton(type: .system)
        toggle.setTitle("返回客户端", for: .normal)
        toggle.addTarget(self, action: #selector(switchPane), for: .touchUpInside)
        self.toggle = toggle
        let close = UIButton(type: .system)
        close.setTitle("关闭考试窗口", for: .normal)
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
        for c in job["cookies"] as? [[String: Any]] ?? [] {
            guard let name = c["name"] as? String, let value = c["value"] as? String,
                  let host = c["domain"] as? String, let path = c["path"] as? String else { continue }
            let domain = host.trimmingCharacters(in: CharacterSet(charactersIn: "."))
            guard ["chaoxing.com","passport2.chaoxing.com","mooc1.chaoxing.com","mooc1-api.chaoxing.com"].contains(domain) else { continue }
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
        guard let url = action.request.url else { decisionHandler(.cancel); return }
        if action.targetFrame?.isMainFrame == false { decisionHandler(.allow); return }
        if (stage == "account" && url.absoluteString == account) || isExamURL(url) {
            if action.targetFrame == nil { webView.load(action.request); decisionHandler(.cancel) }
            else { decisionHandler(.allow) }
        } else {
            decisionHandler(.cancel)
            if pending != nil { abortBeforeEntry() }
        }
    }
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        guard webView === exam, let job = pending else { return }
        let window = active
        if stage == "account", webView.url?.absoluteString == account {
            stage = "verify"
            webView.evaluateJavaScript("document.querySelector('#uid')?.textContent.trim()") { [weak self] value, _ in
                guard let self, self.active == window, self.pending != nil else { return }
                guard let id = value as? String, id == job["uid"] as? String else { self.abortBeforeEntry(); return }
                self.stage = "list"
                webView.load(URLRequest(url: URL(string: self.list)!))
            }
        } else if stage == "list", webView.url?.path == URL(string: list)?.path, let script = job["script"] as? String {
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
        if let job = pending { reply(job, ["failed_before_open":true]) }
        dismiss()
    }
    @objc private func switchPane() {
        guard let exam else { return }
        exam.isHidden.toggle()
        client?.isHidden = !exam.isHidden
        toggle?.setTitle(exam.isHidden ? "查看官方试卷" : "返回客户端", for: .normal)
        layout()
    }
    func layout() {
        guard let client, let root = parent?.view else { return }
        let top = strip == nil ? 0 : root.safeAreaInsets.top + 48
        client.frame = root.bounds.inset(by: UIEdgeInsets(top:top,left:0,bottom:0,right:0))
    }
    @objc private func closePressed() {
        let dialog = UIAlertController(title:"关闭考试窗口？",message:"关闭不会替你保存或交卷，平台倒计时可能继续。请先核对考试记录。",preferredStyle:.alert)
        dialog.addAction(UIAlertAction(title:"返回",style:.cancel))
        dialog.addAction(UIAlertAction(title:"关闭窗口",style:.destructive) { [weak self] _ in self?.dismiss() })
        parent?.present(dialog,animated:true)
    }
    private func dismiss() {
        if !active.isEmpty { post(["event":"closed","window":active]) }
        active = ""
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
    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) { dismiss() }
}
