import Foundation
import UserNotifications
import WebKit

/// A main-frame-only bridge for local reminders. No push registration, URLs, user
/// content or credentials enter a notification. UI handoffs are serialized so
/// account changes cannot race a previous request to schedule reminders.
@MainActor
final class LocalAlerts: NSObject, WKScriptMessageHandlerWithReply, UNUserNotificationCenterDelegate {
    weak var browser: WKWebView?
    var origin: URL?
    private var last: Task<Void, Never>?
    private let setting = "axxt.local.reminders.v1"
    private let prefix = "axxt.local.reminder."
    private enum Failure: Error { case invalid, denied, changed }

    func install(_ config: WKWebViewConfiguration) {
        config.userContentController.addScriptMessageHandler(self, contentWorld: .page, name: "axxtAlerts")
    }
    private func local(_ candidate: URL?) -> Bool {
        guard let u = candidate, let origin else { return false }
        return u.scheme == "http" && u.host == "127.0.0.1" && u.port == origin.port
            && u.user == nil && u.password == nil && u.path == "/"
    }
    func userContentController(_ userContentController: WKUserContentController,
                               didReceive message: WKScriptMessage,
                               replyHandler: @escaping (Any?, String?) -> Void) {
        guard message.name == "axxtAlerts", message.frameInfo.isMainFrame,
              let client = browser, message.webView === client, client.window != nil,
              local(origin), local(client.url), local(message.frameInfo.request.url),
              let body = message.body as? [String: Any] else {
            replyHandler(nil, "此页面无法管理系统提醒。")
            return
        }
        let previous = last
        last = Task { @MainActor [weak self] in
            await previous?.value
            guard let self, self.local(self.browser?.url) else {
                replyHandler(nil, "提醒页面已关闭。")
                return
            }
            do { replyHandler(try await self.handle(body), nil) }
            catch Failure.denied { replyHandler(nil, "通知权限未获准，请检查系统设置。") }
            catch Failure.changed { replyHandler(nil, "账号已变化，请重新开启提醒。") }
            catch { replyHandler(nil, "未能安排本机提醒，请检查系统设置。") }
        }
    }

    private var settings: [String: Any] {
        UserDefaults.standard.dictionary(forKey: setting) ?? ["mask": 0, "count": 0]
    }
    private func clear(_ center: UNUserNotificationCenter) async {
        UserDefaults.standard.removeObject(forKey: setting)
        let pending = await center.pendingNotificationRequests()
        let delivered = await center.deliveredNotifications()
        center.removePendingNotificationRequests(withIdentifiers:
            pending.map(\.identifier).filter { $0.hasPrefix(prefix) })
        center.removeDeliveredNotifications(withIdentifiers:
            delivered.map { $0.request.identifier }.filter { $0.hasPrefix(prefix) })
    }

    private func handle(_ body: [String: Any]) async throws -> [String: Any] {
        guard let op = body["op"] as? String else { throw Failure.invalid }
        let saved = settings
        if op == "status" { return saved }
        let center = UNUserNotificationCenter.current()
        if op == "clear" {
            if (saved["mask"] as? Int ?? 0) > 0 { await clear(center) }
            return settings
        }
        guard let scope = body["scope_id"] as? String,
              scope.range(of: #"^[a-f0-9]{64}\z"#, options: .regularExpression) != nil,
              let mask = body["mask"] as? Int, (1...3).contains(mask) else { throw Failure.invalid }
        if op == "enable" {
            // Invoked only by the explicit confirmation button in the bundled client.
            guard try await center.requestAuthorization(options: [.alert, .sound]) else {
                throw Failure.denied
            }
            if saved["scope_id"] as? String != scope { await clear(center) }
            UserDefaults.standard.set(["mask": mask, "scope_id": scope, "count": 0], forKey: setting)
            return settings
        }
        guard op == "replace", saved["scope_id"] as? String == scope,
              saved["mask"] as? Int == mask else { throw Failure.changed }
        let auth = await center.notificationSettings()
        guard auth.authorizationStatus == .authorized || auth.authorizationStatus == .provisional else {
            await clear(center)
            throw Failure.denied
        }
        let now = Int(Date().timeIntervalSince1970)
        func slots(_ key: String) throws -> [String: (Int, String)] {
            guard let rows = body[key] as? [[String: Any]], rows.count <= 32 else { throw Failure.invalid }
            var result: [String: (Int, String)] = [:]
            for row in rows {
                guard let at = row["at"] as? Int, let kind = row["kind"] as? String,
                      (kind == "planner" && mask & 1 == 1 || kind == "notice" && mask & 2 == 2),
                      ((now - 86520)...(now + 604920)).contains(at) else { throw Failure.invalid }
                let id = prefix + scope.prefix(16) + "." + kind + "." + String(at)
                result[String(id)] = (at, kind)
            }
            return result
        }
        let items = try slots("items").filter { $0.value.0 > now }
        let recent = try slots("recent")
        center.delegate = self
        let pending = await center.pendingNotificationRequests()
        let existing = Set(pending.map(\.identifier).filter { $0.hasPrefix(prefix) })
        center.removePendingNotificationRequests(withIdentifiers: Array(existing.subtracting(items.keys).subtracting(recent.keys)))
        let delivered = await center.deliveredNotifications()
        center.removeDeliveredNotifications(withIdentifiers: delivered.map { $0.request.identifier }
            .filter { $0.hasPrefix(prefix) && recent[$0] == nil && items[$0] == nil })
        for (id, (at, kind)) in items where !existing.contains(id) {
            let content = UNMutableNotificationContent()
            content.title = "Agent 学习通"
            content.body = kind == "planner" ? "有日程到达提醒时间，请打开应用查看。" : "有通知到达提醒时间，请打开应用查看。"
            content.sound = .default
            var calendar = Calendar(identifier: .gregorian)
            calendar.timeZone = TimeZone(secondsFromGMT: 0)!
            let when = calendar.dateComponents([.year, .month, .day, .hour, .minute, .second, .timeZone],
                from: Date(timeIntervalSince1970: TimeInterval(at)))
            let trigger = UNCalendarNotificationTrigger(dateMatching: when, repeats: false)
            if trigger.nextTriggerDate() != nil {
                try await center.add(UNNotificationRequest(identifier: id, content: content, trigger: trigger))
            }
        }
        let after = await center.pendingNotificationRequests()
        let count = after.filter { items[$0.identifier] != nil }.count
        UserDefaults.standard.set(["mask": mask, "scope_id": scope, "count": count], forKey: setting)
        return settings
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter,
                                            willPresent notification: UNNotification,
                                            withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void) {
        let id = notification.request.identifier
        Task { @MainActor [weak self] in
            guard let self, let scope = self.settings["scope_id"] as? String,
                  id.hasPrefix(self.prefix + String(scope.prefix(16)) + ".") else {
                completionHandler([])
                return
            }
            completionHandler([.banner, .list, .sound])
        }
    }
}
