import AppKit
import WebKit

/// Thin native wrapper. The bundled Rust executable owns all account and network access.
@main
final class Desktop: NSObject, NSApplicationDelegate, WKNavigationDelegate, WKUIDelegate {
    private var window: NSWindow!
    private var web: WKWebView!
    private var child: Process?
    private var root: URL?
    private var smoke = false
    private let position = CurrentPosition()
    private let offline = OfflineFiles()
    private let alerts = LocalAlerts()

    static func main() {
        let application = NSApplication.shared
        let controller = Desktop()
        application.delegate = controller
        withExtendedLifetime(controller) { application.run() }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let args = ProcessInfo.processInfo.arguments
        smoke = args.contains("--smoke-test")
        NSApp.setActivationPolicy(smoke ? .accessory : .regular)
        let menu = NSMenu()
        let appMenu = NSMenu()
        let appRoot = NSMenuItem()
        menu.addItem(appRoot)
        appRoot.submenu = appMenu
        appMenu.addItem(withTitle: "退出 Agent 学习通", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        let edit = NSMenu(title: "编辑")
        for (label, selector, key) in [("撤销","undo:","z"),("剪切","cut:","x"),("复制","copy:","c"),("粘贴","paste:","v"),("全选","selectAll:","a")] {
            edit.addItem(withTitle: label, action: NSSelectorFromString(selector), keyEquivalent: key)
        }
        let editRoot = NSMenuItem()
        menu.addItem(editRoot)
        editRoot.submenu = edit
        NSApp.mainMenu = menu
        window = NSWindow(contentRect: NSMakeRect(0,0,1210,865), styleMask: [.titled,.resizable,.miniaturizable,.closable], backing: .buffered, defer: false)
        window.title = "Agent 学习通"
        window.minSize = NSMakeSize(750,590)
        window.center()
        window.isReleasedWhenClosed = false
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = .nonPersistent()
        position.install(configuration)
        offline.install(configuration)
        let demo = smoke || args.contains("--demo")
        if !demo { alerts.install(configuration) }
        configuration.applicationNameForUserAgent = "AgentXuexitong/0.2"
        web = WKWebView(frame: window.contentView!.bounds, configuration: configuration)
        position.browser = web
        offline.browser = web
        alerts.browser = web
        web.navigationDelegate = self
        web.uiDelegate = self
        web.autoresizingMask = [.width, .height]
        window.contentView = web
        if !smoke {
            window.makeKeyAndOrderFront(nil)
            NSApp.activate(ignoringOtherApps: true)
        }
        let process = Process()
        process.executableURL = Bundle.main.url(forAuxiliaryExecutable: "axxt")
        process.arguments = ["ui", "--print-url"] + (smoke || args.contains("--demo") ? ["--demo"] : [])
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = FileHandle.nullDevice
        process.standardInput = FileHandle.nullDevice
        child = process
        do { try process.run() } catch { fail(); return }
        DispatchQueue.global().async {
            let bytes = pipe.fileHandleForReading.availableData
            let result = String(data: bytes, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines)
            DispatchQueue.main.async {
                guard let result, let url = URL(string: result),
                      url.host == "127.0.0.1", url.scheme == "http", url.fragment != nil else {
                    self.fail(); return
                }
                self.root = url
                self.position.origin = url
                self.offline.origin = url
                if !demo { self.alerts.origin = url }
                self.web.load(URLRequest(url: url))
                if self.smoke { self.verify(0) }
            }
        }
        if smoke {
            DispatchQueue.main.asyncAfter(deadline: .now()+25) { self.fail() }
        }
    }

    private func verify(_ n: Int) {
        web.evaluateJavaScript("document.querySelectorAll('.lesson').length") { result,_ in
            if (result as? Int) == 3 {
                print("Desktop UI rendered the three synthetic lessons")
                NSApp.terminate(nil)
            } else if n < 50 {
                DispatchQueue.main.asyncAfter(deadline: .now()+0.35) { self.verify(n+1) }
            } else { self.fail() }
        }
    }

    private func fail() {
        if !smoke {
            let alert = NSAlert()
            alert.messageText = "本机服务启动失败"
            alert.informativeText = "请检查应用是否完整，或使用 axxt doctor 查看本地状态。"
            alert.runModal()
        }
        NSApp.terminate(nil)
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        if action.navigationType == .linkActivated, action.sourceFrame.isMainFrame,
           action.targetFrame?.isMainFrame == true, action.request.httpMethod == "GET",
           let book = action.request.url, let local = root,
           action.sourceFrame.securityOrigin.host == local.host,
           action.sourceFrame.securityOrigin.port == local.port,
           action.sourceFrame.securityOrigin.protocol == local.scheme,
           book.absoluteString.range(of: #"^https://(?:book[.]chaoxing[.]com/ebook/read_[0-9a-f]{41}[.]html|ssvideo[.]superlib[.]com/pc/video/play[?]sid=[0-9]{10}&d=[0-9a-f]{32})$"#, options: .regularExpression) != nil {
            decisionHandler(.cancel)
            NSWorkspace.shared.open(book)
            return
        }
        guard let dest = action.request.url, let root,
              dest.host == root.host, dest.port == root.port, dest.scheme == root.scheme,
              dest.user == nil, dest.password == nil else { decisionHandler(.cancel); return }
        decisionHandler(.allow)
    }

    func webView(_ webView: WKWebView, runOpenPanelWith params: WKOpenPanelParameters,
                 initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping ([URL]?) -> Void) {
        guard frame.isMainFrame else { completionHandler(nil); return }
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = false
        panel.canChooseDirectories = false
        panel.beginSheetModal(for: window) { decision in
            completionHandler(decision == .OK ? panel.urls : nil)
        }
    }
    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        if let root { webView.load(URLRequest(url: root)) }
    }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
    func applicationWillTerminate(_ notification: Notification) {
        if let child, child.isRunning { child.terminate(); child.waitUntilExit() }
    }
}
