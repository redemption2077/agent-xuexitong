import UIKit
import WebKit

/// Interactive first-party sign-in. This view has no script message handlers
/// and never shares its website store with the workspace or course windows.
final class SignInPane: NSObject, WKNavigationDelegate {
    private weak var owner: UIViewController?
    private var pane: UIView?
    private var browser: WKWebView?
    private weak var address: UILabel?
    private weak var confirm: UIButton?
    private var timer: Timer?
    private var until: Date?
    private var request: String?
    private static let login = "https://passport2.chaoxing.com/login?refer=https%3A%2F%2Fi.chaoxing.com"
    private static let hosts: Set<String> = ["chaoxing.com", "passport2.chaoxing.com", "passport.chaoxing.com",
                                            "i.chaoxing.com", "mooc1.chaoxing.com", "mooc2-ans.chaoxing.com"]
    private static let agent = "Mozilla/5.0 (iPhone; CPU iPhone OS 16_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148 AgentXuexitong/0.2"
    init(parent: UIViewController) {
        owner = parent
        super.init()
        timer = Timer.scheduledTimer(withTimeInterval: 0.45, repeats: true) { [weak self] _ in
            self?.tick()
        }
    }
    deinit {
        timer?.invalidate()
        if let request { Self.deliver(request, "") }
    }

    static func permits(_ url: URL, final: Bool) -> Bool {
        guard url.scheme == "https", let host = url.host, url.port == nil,
              url.user == nil, url.password == nil else { return false }
        if hosts.contains(host) { return true }
        return !final && (host.hasSuffix(".chaoxing.com") || host.hasSuffix(".edu.cn"))
    }

    private func tick() {
        if let until, Date() >= until { finish(""); return }
        guard request == nil, let owner, owner.view.window != nil,
              UIApplication.shared.applicationState == .active,
              owner.presentedViewController == nil, let ptr = axxt_login_fetch() else { return }
        defer { axxt_exam_free(ptr) }
        request = String(cString: ptr)
        until = Date().addingTimeInterval(295)
        guard let start = URL(string: Self.login) else { finish(""); return }

        let root = UIView()
        root.backgroundColor = .systemBackground
        owner.view.addSubview(root)
        root.translatesAutoresizingMaskIntoConstraints = false
        let strip = UIStackView()
        strip.spacing = 8
        strip.alignment = .center
        let label = UILabel()
        label.textAlignment = .center
        label.adjustsFontSizeToFitWidth = true
        label.minimumScaleFactor = 0.8
        label.font = .systemFont(ofSize: 13, weight: .medium)
        label.numberOfLines = 2
        label.text = start.host
        label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        address = label
        let cancel = UIButton(type: .system)
        cancel.setTitle("取消", for: .normal)
        cancel.addTarget(self, action: #selector(leave), for: .touchUpInside)
        let save = UIButton(type: .system)
        save.setTitle("完成登录", for: .normal)
        save.addTarget(self, action: #selector(saveSession), for: .touchUpInside)
        save.isEnabled = false
        confirm = save
        for button in [cancel, save] {
            button.setContentHuggingPriority(.required, for: .horizontal)
            button.setContentCompressionResistancePriority(.required, for: .horizontal)
        }
        for item in [cancel, label, save] { strip.addArrangedSubview(item) }
        strip.translatesAutoresizingMaskIntoConstraints = false
        root.addSubview(strip)

        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.preferences.javaScriptCanOpenWindowsAutomatically = false
        let web = WKWebView(frame: .zero, configuration: config)
        web.navigationDelegate = self
        web.customUserAgent = Self.agent
        web.translatesAutoresizingMaskIntoConstraints = false
        root.addSubview(web)
        browser = web
        pane = root
        let safe = root.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            root.leadingAnchor.constraint(equalTo: owner.view.leadingAnchor),
            root.trailingAnchor.constraint(equalTo: owner.view.trailingAnchor),
            root.topAnchor.constraint(equalTo: owner.view.topAnchor),
            root.bottomAnchor.constraint(equalTo: owner.view.bottomAnchor),
            strip.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 14),
            strip.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -14),
            strip.topAnchor.constraint(equalTo: safe.topAnchor),
            strip.heightAnchor.constraint(equalToConstant: 48),
            web.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            web.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            web.topAnchor.constraint(equalTo: strip.bottomAnchor),
            web.bottomAnchor.constraint(equalTo: safe.bottomAnchor)
        ])
        web.load(URLRequest(url: start, cachePolicy: .reloadIgnoringLocalCacheData))
    }

    @objc private func leave() { finish("") }
    @objc private func saveSession() {
        guard let web = browser, let url = web.url, !web.isLoading,
              Self.permits(url, final: true), let id = request else { return }
        confirm?.isEnabled = false
        web.configuration.websiteDataStore.httpCookieStore.getAllCookies { [weak self, weak web] cookies in
            guard let self, let web, self.browser === web, self.request == id,
                  web.url == url, !web.isLoading else { return }
            let rows: [[String: Any]] = cookies.compactMap { c in
                let domain = c.domain.lowercased()
                let host = domain.hasPrefix(".") ? String(domain.dropFirst()) : domain
                guard Self.hosts.contains(host), c.expiresDate ?? .distantFuture > Date() else { return nil }
                var row: [String: Any] = ["name": c.name, "value": c.value, "domain": domain,
                    "hostOnly": !domain.hasPrefix("."), "path": c.path, "httpOnly": c.isHTTPOnly]
                if let expires = c.expiresDate { row["expires"] = Int64(expires.timeIntervalSince1970) }
                return row
            }
            guard rows.contains(where: { $0["name"] as? String == "_uid" }),
                  let data = try? JSONSerialization.data(withJSONObject: ["agent": Self.agent, "cookies": rows]),
                  data.count <= 262144, let text = String(data: data, encoding: .utf8) else {
                self.confirm?.isEnabled = true
                self.address?.text = "请先完成登录\n" + (url.host ?? "")
                return
            }
            self.finish(text)
        }
    }
    private static func deliver(_ id: String, _ result: String) {
        id.withCString { key in result.withCString { value in axxt_login_closed(key, value) } }
    }
    private func finish(_ text: String) {
        guard let id = request else { return }
        request = nil
        until = nil
        browser?.stopLoading()
        browser?.navigationDelegate = nil
        pane?.removeFromSuperview()
        pane = nil
        browser = nil
        Self.deliver(id, text)
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        guard let url = action.request.url, Self.permits(url, final: false) else {
            decisionHandler(.cancel)
            return
        }
        if action.targetFrame?.isMainFrame == true {
            confirm?.isEnabled = false
            address?.text = url.host
        }
        decisionHandler(.allow)
    }
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        guard let url = webView.url else { return }
        address?.text = url.host
        confirm?.isEnabled = Self.permits(url, final: true)
    }
    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) { leave() }
}
