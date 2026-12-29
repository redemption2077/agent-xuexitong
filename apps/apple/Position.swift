import Foundation
import WebKit
import CoreLocation

/// Attached only to the local client. The official site and exam WebViews never get a bridge.
final class CurrentPosition: NSObject, WKScriptMessageHandlerWithReply, CLLocationManagerDelegate {
    weak var browser: WKWebView?
    var origin: URL?
    private var manager: CLLocationManager?
    private var callback: ((Any?, String?) -> Void)?
    private var timer: Timer?
    private var requested = false

    func install(_ config: WKWebViewConfiguration) {
        config.userContentController.addScriptMessageHandler(self, contentWorld: .page, name: "axxtPosition")
    }
    func userContentController(_ userContentController: WKUserContentController,
                               didReceive message: WKScriptMessage,
                               replyHandler: @escaping (Any?, String?) -> Void) {
        guard message.name == "axxtPosition", (message.body as? String) == "once", message.frameInfo.isMainFrame,
              let client = browser, message.webView === client, let home = origin,
              let frame = message.frameInfo.request.url, frame.scheme == "http", frame.host == "127.0.0.1",
              frame.port == home.port, frame.user == nil, frame.password == nil, frame.path == "/",
              client.url?.host == frame.host, client.url?.port == home.port, client.window != nil,
              callback == nil else { replyHandler(nil, "无法从该页面定位，或上一请求尚未结束。"); return }
        callback = replyHandler
        let m = CLLocationManager()
        manager = m
        requested = false
        m.delegate = self
        m.desiredAccuracy = kCLLocationAccuracyBest
        timer = Timer.scheduledTimer(withTimeInterval: 35, repeats: false) { [weak self] _ in
            self?.finish(nil, "暂时无法定位，请检查系统设置。")
        }
        if m.authorizationStatus == .notDetermined {
            m.requestWhenInUseAuthorization()
        } else {
            locationManagerDidChangeAuthorization(m)
        }
    }
    private func finish(_ point: [String:Any]?, _ error: String?) {
        timer?.invalidate()
        timer = nil
        manager?.delegate = nil
        manager?.stopUpdatingLocation()
        manager = nil
        let reply = callback
        callback = nil
        reply?(point, error)
    }
    func locationManagerDidChangeAuthorization(_ m: CLLocationManager) {
        guard m === manager, callback != nil else { return }
        switch m.authorizationStatus {
        case .notDetermined: break
        case .denied, .restricted: finish(nil, "系统未授权定位。可在隐私与安全性设置里更改。")
        default:
            if !requested {
                requested = true
                m.requestLocation()
            }
        }
    }
    func locationManager(_ m: CLLocationManager, didUpdateLocations locations: [CLLocation]) {
        guard m === manager else { return }
        guard let p = locations.last, CLLocationCoordinate2DIsValid(p.coordinate), p.horizontalAccuracy > 0,
              abs(p.timestamp.timeIntervalSinceNow) < 60, p.sourceInformation?.isSimulatedBySoftware != true else {
            finish(nil, "没有取得有效的当前设备位置。"); return
        }
        finish(["longitude": p.coordinate.longitude, "latitude": p.coordinate.latitude,
                "measured_at": Int(p.timestamp.timeIntervalSince1970), "accuracy_m": p.horizontalAccuracy], nil)
    }
    func locationManager(_ m: CLLocationManager, didFailWithError error: Error) {
        if m === manager { finish(nil, "系统定位失败，请检查定位权限和网络。") }
    }
}
