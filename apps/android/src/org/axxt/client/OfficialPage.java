package org.axxt.client;

import java.net.URI;
import java.util.Set;

/** Canonical official destinations. No user URL or script is an API input. */
final class OfficialPage {
    static final String ACCOUNT = "https://passport2.chaoxing.com/mooc/accountManage";
    static final String LIST = "https://mooc1-api.chaoxing.com/exam-ans/exam/test/examcode/examlist";
    private static final String CARDS = "https://mooc1[.]chaoxing[.]com/mooc-ans/knowledge/cards[?]clazzid=[0-9]{1,24}&courseid=[0-9]{1,24}&knowledgeid=[0-9]{1,24}&num=(?:[0-9]|[12][0-9]|3[01])&ut=s&cpi=[0-9]{1,24}&mooc2=1";
    private static final String COURSE = "https://mooc1[.]chaoxing[.]com/visit/stucoursemiddle[?]courseid=[0-9]{1,24}&clazzid=[0-9]{1,24}&cpi=[0-9]{1,24}&ismooc2=1&v=2";
    private static final String ACTIVITIES = "https://mobilelearn[.]chaoxing[.]com/page/active/stuActiveList[?]courseid=[0-9]{1,24}&clazzid=[0-9]{1,24}&cpi=[0-9]{1,24}&ut=s";
    private static final String LIVE = "https://zhibo[.]chaoxing[.]com/[0-9]{1,24}";
    private static final String SYNC_LESSON = "https://x[.]chaoxing[.]com/course/begin[?]connectCode=[A-Z0-9]{4,5}";
    private static final String MICRO = "https://appswh[.]chaoxing[.]com/(?:vclass/page|screen/vclass)/view/[A-Za-z0-9_-]{1,96}";
    private static final String GRAPH = "https://stat2-ans[.]chaoxing[.]com/(?:stat2/)?study-knowledge/index[?]courseId=[0-9]{1,24}&clazzId=[0-9]{1,24}";
    private static final String PRACTICE = "https://mooc2-ans[.]chaoxing[.]com/(?:mooc2-ans/ai-evaluate/v2/answer|mooc2-ans-vue/situationalDialogue)[?]courseid=[0-9]{1,24}&clazzid=[0-9]{1,24}&cpi=[0-9]{1,24}&publishRelationUuid=[0-9a-fA-F]{8}-(?:[0-9a-fA-F]{4}-){3}[0-9a-fA-F]{12}";
    private static final String ACTION = "(?:ForAnswer|AndAnsDetail)";
    private static final String PAGE = "(?:stu/taskDetailStu"+ACTION+"|notGroup/taskDetailStu"+ACTION+"NotGroup)";
    private static final String GROUP = "https://mobilelearn[.]chaoxing[.]com/page/(?:renwu/"+PAGE+"|renwuNew/"+PAGE+"_new)"+
        "[?]activeId=[0-9]{1,24}&courseId=[0-9]{1,24}&classId=[0-9]{1,24}&fid=[0-9]{1,24}&returnType=3";
    final String purpose, address, name;
    final boolean scripted, closable;
    private final Set<String> sites;

    private OfficialPage(String purpose,String address,String name,String... domains) {
        this.purpose=purpose; this.address=address; this.name=name;
        scripted=!purpose.equals("live")&&!purpose.equals("course")&&!purpose.equals("profile");
        closable=purpose.equals("notice")||purpose.equals("chat")||purpose.equals("study")||purpose.equals("course")||purpose.equals("profile")||purpose.equals("graph");
        sites=new java.util.HashSet<>(java.util.Arrays.asList(domains));
    }
    boolean acceptsCookie(String domain){
        return domain.equals("chaoxing.com")||domain.equals("passport2.chaoxing.com")||sites.contains(domain);
    }
    static OfficialPage create(String purpose,String url) {
        switch(purpose) {
            case "profile": if(url.equals(ACCOUNT))return new OfficialPage(purpose,url,"账号窗口","passport2.chaoxing.com"); break;
            case "graph": if(url.matches(GRAPH))return new OfficialPage(purpose,url,"课程图谱","stat2-ans.chaoxing.com"); break;
            case "exam": if(url.equals(LIST))return new OfficialPage(purpose,url,"考试窗口","mooc1.chaoxing.com","mooc1-api.chaoxing.com"); break;
            case "group": if(url.matches(GROUP))return new OfficialPage(purpose,url,"分组任务","mobilelearn.chaoxing.com"); break;
            case "notice": if(url.equals("https://notice.chaoxing.com/pc/notice/myNotice"))return new OfficialPage(purpose,url,"通知窗口","notice.chaoxing.com"); break;
            case "chat": if(url.equals("https://fe.chaoxing.com/front/webim/index.html"))return new OfficialPage(purpose,url,"消息窗口","fe.chaoxing.com","learn.chaoxing.com"); break;
            case "study": if(url.matches(CARDS))return new OfficialPage(purpose,url,"学习窗口","mooc1.chaoxing.com","mooc1-2.chaoxing.com","mooc2-ans.chaoxing.com"); break;
            case "course":
                if(url.matches(COURSE))return new OfficialPage(purpose,url,"课程窗口","mooc1.chaoxing.com","mooc1-2.chaoxing.com","mooc2-ans.chaoxing.com");
                if(url.matches(PRACTICE))return new OfficialPage(purpose,url,"实践窗口","mooc2-ans.chaoxing.com");
                break;
            case "live":
                if(url.matches(SYNC_LESSON))return new OfficialPage(purpose,url,"同步课堂","x.chaoxing.com");
                if(url.matches(MICRO))return new OfficialPage(purpose,url,"速课窗口","appswh.chaoxing.com");
                if(url.matches(LIVE)||url.matches(CARDS)||url.matches(ACTIVITIES))
                return new OfficialPage(purpose,url,"直播窗口","mooc1.chaoxing.com","mobilelearn.chaoxing.com","zhibo.chaoxing.com"); break;
            default: break;
        }
        return null;
    }
    OfficialPage nextCard(String target){
        if(!purpose.equals("study") || !address.replaceFirst("&num=[0-9]+&","&").equals(target.replaceFirst("&num=[0-9]+&","&")))return null;
        return create("study",target);
    }
    boolean allows(String text) {
        if(text==null)return false;
        if(address.equals(text))return true;
        URI u;
        try {u=URI.create(text);}catch(IllegalArgumentException bad){return false;}
        String host=u.getHost(), path=u.getRawPath();
        if(host==null||!"https".equals(u.getScheme())||!host.equals(u.getRawAuthority())||path==null||path.contains("%")||path.contains(".."))return false;
        switch(purpose) {
            case "graph": return text.matches(GRAPH) && URI.create(address).getRawQuery().equals(u.getRawQuery());
            case "exam": return sites.contains(host)&&path.startsWith("/exam-ans/");
            case "chat": return host.equals("fe.chaoxing.com")&&path.startsWith("/front/webim/");
            case "notice": return host.equals("notice.chaoxing.com")&&path.startsWith("/pc/notice/");
            case "live": return (address.matches(CARDS)||address.matches(ACTIVITIES))&&text.matches(LIVE);
            case "course":
                if(address.matches(PRACTICE))return false;
                String root=host.equals("mooc2-ans.chaoxing.com")?"/mooc2-ans/":"/mooc-ans/";
                if(!sites.contains(host)||u.getRawQuery()==null||!(path.equals(root+"mycourse/studentcourse")||
                    path.equals(root+"mycourse/studentstudy")||path.equals(root+"knowledge/cards")))return false;
                for(String key:new String[]{"courseid","clazzid","cpi"}){
                    String expected=null;
                    for(String pair:URI.create(address).getQuery().split("&"))
                        if(pair.startsWith(key+"="))expected=pair.substring(key.length()+1);
                    int count=0;
                    for(String pair:u.getRawQuery().split("&")){
                        String[] fields=pair.split("=",2);
                        if(fields[0].contains("%"))return false;
                        if(fields[0].equalsIgnoreCase(key)){
                            if(fields.length!=2||!fields[1].equals(expected))return false;
                            count++;
                        }
                    }
                    if(count!=1 && !(key.equals("cpi")&&count==0))return false;
                }
                return true;
            default: return false;
        }
    }
    String warning(){
        switch(purpose){
            case "exam":return "关闭不会替你保存或交卷，平台倒计时可能继续。请先核对考试记录。";
            case "group":return "关闭不会替你提交，未保存的内容可能丢失。请先核对本人和小组的提交记录。";
            case "study":return "关闭后停止本次学习。已播放或阅读的内容是否完成，请回到客户端核对平台记录。";
            default:return "请先核对页面记录。关闭可能丢失未保存的内容。";
        }
    }
}
