import Foundation

/// No caller-supplied URL is accepted. Rust independently builds these canonical
/// destinations from the confirmed course, class, chapter, task and login.
struct OfficialPage {
    static let account = "https://passport2.chaoxing.com/mooc/accountManage"
    static let list = "https://mooc1-api.chaoxing.com/exam-ans/exam/test/examcode/examlist"
    private static let cards = #"https://mooc1[.]chaoxing[.]com/mooc-ans/knowledge/cards[?]clazzid=[0-9]{1,24}&courseid=[0-9]{1,24}&knowledgeid=[0-9]{1,24}&num=(?:[0-9]|[12][0-9]|3[01])&ut=s&cpi=[0-9]{1,24}&mooc2=1"#
    private static let course = #"https://mooc1[.]chaoxing[.]com/visit/stucoursemiddle[?]courseid=[0-9]{1,24}&clazzid=[0-9]{1,24}&cpi=[0-9]{1,24}&ismooc2=1&v=2"#
    private static let activities = #"https://mobilelearn[.]chaoxing[.]com/page/active/stuActiveList[?]courseid=[0-9]{1,24}&clazzid=[0-9]{1,24}&cpi=[0-9]{1,24}&ut=s"#
    private static let live = #"https://zhibo[.]chaoxing[.]com/[0-9]{1,24}"#
    private static let syncLesson = #"https://x[.]chaoxing[.]com/course/begin[?]connectCode=[A-Z0-9]{4,5}"#
    private static let micro = #"https://appswh[.]chaoxing[.]com/(?:vclass/page|screen/vclass)/view/[A-Za-z0-9_-]{1,96}"#
    private static let graph = #"https://stat2-ans[.]chaoxing[.]com/(?:stat2/)?study-knowledge/index[?]courseId=[0-9]{1,24}&clazzId=[0-9]{1,24}"#
    private static let practice = #"https://mooc2-ans[.]chaoxing[.]com/(?:mooc2-ans/ai-evaluate/v2/answer|mooc2-ans-vue/situationalDialogue)[?]courseid=[0-9]{1,24}&clazzid=[0-9]{1,24}&cpi=[0-9]{1,24}&publishRelationUuid=[0-9a-fA-F]{8}-(?:[0-9a-fA-F]{4}-){3}[0-9a-fA-F]{12}"#
    private static let group = {
        let action = "(?:ForAnswer|AndAnsDetail)"
        let page = "(?:stu/taskDetailStu\(action)|notGroup/taskDetailStu\(action)NotGroup)"
        let path = "https://mobilelearn[.]chaoxing[.]com/page/(?:renwu/\(page)|renwuNew/\(page)_new)"
        return path + #"[?]activeId=[0-9]{1,24}&courseId=[0-9]{1,24}&classId=[0-9]{1,24}&fid=[0-9]{1,24}&returnType=3"#
    }()
    private static func matches(_ text: String, _ pattern: String) -> Bool {
        text.range(of: pattern, options: .regularExpression) == text.startIndex..<text.endIndex
    }

    let purpose: String
    let address: String
    let name: String
    let sites: [String]
    var scripted: Bool { ["exam", "group", "notice", "chat", "study", "graph"].contains(purpose) }
    var closable: Bool { ["notice", "chat", "study", "course", "profile", "graph"].contains(purpose) }
    init?(_ purpose: String, _ address: String) {
        self.purpose = purpose
        self.address = address
        switch purpose {
        case "profile" where address == Self.account:
            name = "账号窗口"
            sites = ["passport2.chaoxing.com"]
        case "graph" where Self.matches(address, Self.graph):
            name = "课程图谱"
            sites = ["stat2-ans.chaoxing.com"]
        case "exam" where address == Self.list:
            name = "考试窗口"
            sites = ["mooc1.chaoxing.com", "mooc1-api.chaoxing.com"]
        case "group" where Self.matches(address, Self.group):
            name = "分组任务"
            sites = ["mobilelearn.chaoxing.com"]
        case "chat" where address == "https://fe.chaoxing.com/front/webim/index.html":
            name = "消息窗口"
            sites = ["fe.chaoxing.com", "learn.chaoxing.com"]
        case "notice" where address == "https://notice.chaoxing.com/pc/notice/myNotice":
            name = "通知窗口"
            sites = ["notice.chaoxing.com"]
        case "study" where Self.matches(address, Self.cards):
            name = "学习窗口"
            sites = ["mooc1.chaoxing.com", "mooc1-2.chaoxing.com", "mooc2-ans.chaoxing.com"]
        case "course" where Self.matches(address, Self.course):
            name = "课程窗口"
            sites = ["mooc1.chaoxing.com", "mooc1-2.chaoxing.com", "mooc2-ans.chaoxing.com"]
        case "course" where Self.matches(address, Self.practice):
            name = "实践窗口"
            sites = ["mooc2-ans.chaoxing.com"]
        case "live" where Self.matches(address, Self.syncLesson):
            name = "同步课堂"
            sites = ["x.chaoxing.com"]
        case "live" where Self.matches(address, Self.micro):
            name = "速课窗口"
            sites = ["appswh.chaoxing.com"]
        case "live" where [Self.cards, Self.live, Self.activities].contains(where: { Self.matches(address, $0) }):
            name = "直播窗口"
            sites = ["mooc1.chaoxing.com", "mobilelearn.chaoxing.com", "zhibo.chaoxing.com"]
        default: return nil
        }
    }

    func nextCard(_ target: String) -> OfficialPage? {
        guard purpose == "study", let page = OfficialPage("study", target) else { return nil }
        func key(_ value: String) -> String {
            value.replacingOccurrences(of: #"&num=[0-9]+&"#, with: "&", options: .regularExpression)
        }
        return key(address) == key(target) ? page : nil
    }

    func allows(_ url: URL) -> Bool {
        guard let host = url.host, url.scheme == "https", url.user == nil, url.password == nil, url.port == nil,
              let parts = URLComponents(url: url, resolvingAgainstBaseURL: false),
              !parts.percentEncodedPath.contains("%"), !url.path.contains("..") else { return false }
        if url.absoluteString == address { return true }
        switch purpose {
        case "graph":
            return Self.matches(url.absoluteString, Self.graph) && url.query == URL(string: address)?.query
        case "exam": return sites.contains(host) && url.path.hasPrefix("/exam-ans/")
        case "chat": return host == "fe.chaoxing.com" && url.path.hasPrefix("/front/webim/")
        case "notice": return host == "notice.chaoxing.com" && url.path.hasPrefix("/pc/notice/")
        case "live":
            return (Self.matches(address, Self.cards) || Self.matches(address, Self.activities)) &&
                Self.matches(url.absoluteString, Self.live)
        case "course":
            if Self.matches(address, Self.practice) { return false }
            let root = host == "mooc2-ans.chaoxing.com" ? "/mooc2-ans/" : "/mooc-ans/"
            guard sites.contains(host),
                  ["mycourse/studentcourse", "mycourse/studentstudy", "knowledge/cards"].contains(where: { url.path == root + $0 }),
                  let data = URLComponents(string: address)?.queryItems, let query = parts.queryItems else { return false }
            for field in ["courseid", "clazzid", "cpi"] {
                let found = query.filter { $0.name.lowercased() == field }
                if field == "cpi" && found.isEmpty { continue }
                guard found.count == 1, found[0].value == data.first(where: { $0.name == field })?.value else { return false }
            }
            return true
        default: return false
        }
    }
    var warning: String {
        switch purpose {
        case "exam": return "关闭不会替你保存或交卷，平台倒计时可能继续。请先核对考试记录。"
        case "group": return "关闭不会替你提交，未保存的内容可能丢失。请先核对本人和小组的提交记录。"
        case "study": return "关闭后停止本次学习。已播放或阅读的内容是否完成，请回到客户端核对平台记录。"
        default: return "请先核对页面记录。关闭可能丢失未保存的内容。"
        }
    }
}
