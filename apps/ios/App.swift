import UIKit
import WebKit

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
    func application(_ application: UIApplication, configurationForConnecting session: UISceneSession,
                     options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        let configuration = UISceneConfiguration(name: "Workspace", sessionRole: session.role)
        configuration.delegateClass = WindowScene.self
        return configuration
    }
}

final class WindowScene: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        guard let scene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: scene)
        window.rootViewController = Workspace()
        window.makeKeyAndVisible()
        self.window = window
    }
}

final class Workspace: UIViewController, WKNavigationDelegate, WKUIDelegate {
    private var web: WKWebView!
    private var home: URL?
    private var examPane: ExamPane?
    private var signIn: SignInPane?
    private let position = CurrentPosition()
    private let offline = OfflineFiles()
    private let alerts = LocalAlerts()

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        examPane?.layout()
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        let demo = ProcessInfo.processInfo.arguments.contains("--demo")
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = .nonPersistent()
        position.install(configuration)
        offline.install(configuration)
        if !demo { alerts.install(configuration) }
        configuration.applicationNameForUserAgent = "AgentXuexitong/0.2"
        web = WKWebView(frame: view.bounds, configuration: configuration)
        web.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        web.scrollView.contentInsetAdjustmentBehavior = .never
        position.browser = web
        offline.browser = web
        alerts.browser = web
        web.navigationDelegate = self
        web.uiDelegate = self
        web.isOpaque = false
        view.backgroundColor = .systemBackground
        view.addSubview(web)
        let path = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("AgentXuexitong", isDirectory: true)
        DispatchQueue.global(qos: .userInitiated).async {
            let raw = path.path.withCString { axxt_start($0, demo).map { String(cString: $0) } }
            var base = path
            var privateFiles = URLResourceValues()
            privateFiles.isExcludedFromBackup = true
            try? base.setResourceValues(privateFiles)
            DispatchQueue.main.async {
                guard let s = raw, let url = URL(string: s), url.host == "127.0.0.1", url.scheme == "http" else {
                    let alert = UIAlertController(title: "本机服务未启动", message: "请检查可用空间后重启应用。", preferredStyle: .alert)
                    alert.addAction(UIAlertAction(title: "好", style: .default))
                    self.present(alert, animated: true)
                    return
                }
                self.home = url
                self.position.origin = url
                self.offline.origin = url
                if !demo { self.alerts.origin = url }
                self.examPane = ExamPane(parent: self, client: self.web)
                if !demo { self.signIn = SignInPane(parent: self) }
                self.web.load(URLRequest(url: url))
            }
        }
    }

    override var preferredStatusBarStyle: UIStatusBarStyle { .darkContent }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        if action.navigationType == .linkActivated, action.sourceFrame.isMainFrame,
           action.targetFrame?.isMainFrame == true, action.request.httpMethod == "GET",
           let book = action.request.url, let local = home,
           action.sourceFrame.securityOrigin.host == local.host,
           action.sourceFrame.securityOrigin.port == local.port,
           action.sourceFrame.securityOrigin.protocol == local.scheme,
           book.absoluteString.range(of: #"^https://(?:book[.]chaoxing[.]com/ebook/read_[0-9a-f]{41}[.]html|ssvideo[.]superlib[.]com/pc/video/play[?]sid=[0-9]{10}&d=[0-9a-f]{32})$"#, options: .regularExpression) != nil {
            decisionHandler(.cancel)
            UIApplication.shared.open(book)
            return
        }
        guard let target = action.request.url, let root = home,
              target.host == root.host, target.scheme == root.scheme, target.port == root.port,
              target.user == nil, target.password == nil else { decisionHandler(.cancel); return }
        decisionHandler(.allow)
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        if let home { webView.load(URLRequest(url: home)) }
    }
}
