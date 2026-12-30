import Foundation
import WebKit
#if os(iOS)
import UIKit
#else
import AppKit
#endif

private final class LocalExportTransport: NSObject, URLSessionTaskDelegate {
    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
                    completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil)
    }
}

/// Installed only in the bundled operator UI, never in an official-site WebView.
/// The caller supplies a record ID. Neither the server URL nor the local path comes from JS.
final class OfflineFiles: NSObject, WKScriptMessageHandlerWithReply {
    weak var browser: WKWebView?
    var origin: URL?
    private var callback: ((Any?, String?) -> Void)?
    private var directory: URL?

    func install(_ config: WKWebViewConfiguration) {
        config.userContentController.addScriptMessageHandler(self, contentWorld: .page, name: "axxtOfflineExport")
    }

    private func local(_ url: URL?) -> Bool {
        guard let url, let origin else { return false }
        return url.scheme == "http" && url.host == "127.0.0.1" && url.port == origin.port
            && url.user == nil && url.password == nil && url.path == "/"
    }

    func userContentController(_ userContentController: WKUserContentController,
                               didReceive message: WKScriptMessage,
                               replyHandler: @escaping (Any?, String?) -> Void) {
        guard message.name == "axxtOfflineExport", message.frameInfo.isMainFrame,
              let client = browser, client === message.webView, client.window != nil, callback == nil,
              local(message.frameInfo.request.url), local(client.url), local(origin),
              let root = origin, let token = root.fragment, let port = root.port,
              let body = message.body as? [String: Any],
              let id = body["offline_id"] as? String, let account = body["account_id"] as? String,
              let name = body["name"] as? String, let hash = body["sha256"] as? String,
              let count = body["bytes"] as? Int, (1...524288000).contains(count),
              id.range(of: #"^[A-Za-z0-9_-]{32}\z"#, options: .regularExpression) != nil,
              account.range(of: #"^(primary|demo2|a_[0-9a-f]{24})\z"#, options: .regularExpression) != nil,
              !name.isEmpty, name.utf8.count <= 210, !name.hasPrefix("."),
              name.rangeOfCharacter(from: CharacterSet(charactersIn: "/\\:").union(.controlCharacters)) == nil
        else { replyHandler(nil, "无法从此页面导出，或已有导出正在进行。"); return }

        let peer = body["device_id"] as? String
        let service = peer == nil ? "offline" : "delivery/file"
        guard (peer == nil || peer?.range(of: #"^[A-Za-z0-9_-]{32}\z"#, options: .regularExpression) != nil),
              let url = URL(string: "http://127.0.0.1:\(port)/api/\(service)/\(id)")
        else { replyHandler(nil, "接收设备信息无效。"); return }

        callback = replyHandler
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 120)
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        request.setValue(account, forHTTPHeaderField: "X-Axxt-Account")
        if let peer { request.setValue(peer, forHTTPHeaderField: "X-Axxt-Target") }
        let config = URLSessionConfiguration.ephemeral
        config.connectionProxyDictionary = [:]
        config.httpCookieStorage = nil
        config.urlCredentialStorage = nil
        config.httpShouldSetCookies = false
        config.urlCache = nil
        let transport = URLSession(configuration: config, delegate: LocalExportTransport(), delegateQueue: nil)
        let encoded = Data(name.utf8).base64EncodedString().replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
        let temp = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        let file = temp.appendingPathComponent(name, isDirectory: false)
        transport.downloadTask(with: request) { [weak self] location, response, error in
            defer { transport.finishTasksAndInvalidate() }
            do {
                guard error == nil, let location, let r = response as? HTTPURLResponse,
                      r.statusCode == 200, r.url == url, r.mimeType == "application/octet-stream",
                      r.value(forHTTPHeaderField: "X-Axxt-File") == encoded,
                      r.value(forHTTPHeaderField: "X-Axxt-Sha256") == hash, r.expectedContentLength == Int64(count),
                      try location.resourceValues(forKeys: [.fileSizeKey]).fileSize == count
                else { throw CocoaError(.fileReadCorruptFile) }
                try FileManager.default.createDirectory(at: temp, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
                try FileManager.default.moveItem(at: location, to: file)
                try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path)
                DispatchQueue.main.async { [weak self] in
                    guard let self else { try? FileManager.default.removeItem(at: temp); return }
                    self.directory = temp
                    self.offer(file)
                }
            } catch {
                try? FileManager.default.removeItem(at: temp)
                DispatchQueue.main.async { [weak self] in self?.finish(false, "未能核对本机文件，请刷新离线资料。") }
            }
        }.resume()
    }

    private func offer(_ file: URL) {
        guard let web = browser, local(web.url), let window = web.window
        else { finish(false, "请回到离线资料后重试。"); return }
        #if os(iOS)
        guard let parent = window.rootViewController, parent.presentedViewController == nil
        else { finish(false, "请先关闭其他选择器。"); return }
        let picker = UIDocumentPickerViewController(forExporting: [file], asCopy: true)
        picker.delegate = self
        parent.present(picker, animated: true)
        #else
        let panel = NSSavePanel()
        panel.nameFieldStringValue = file.lastPathComponent
        panel.canCreateDirectories = true
        panel.beginSheetModal(for: window) { [weak self] result in
            guard result == .OK, let target = panel.url else { self?.finish(false); return }
            DispatchQueue.global(qos: .userInitiated).async {
                do {
                    try FileManager.default.copyItem(at: file, to: target)
                    DispatchQueue.main.async { self?.finish(true) }
                } catch {
                    DispatchQueue.main.async { self?.finish(false, "未能保存，请选择有写入权限且未重名的位置。") }
                }
            }
        }
        #endif
    }

    private func finish(_ success: Bool, _ error: String? = nil) {
        if let directory { try? FileManager.default.removeItem(at: directory) }
        directory = nil
        let reply = callback
        callback = nil
        reply?(success, error)
    }
}
#if os(iOS)
extension OfflineFiles: UIDocumentPickerDelegate {
    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) { finish(false) }
    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        finish(!urls.isEmpty)
    }
}
#endif
