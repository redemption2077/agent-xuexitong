package org.axxt.client;

import android.app.Activity;
import android.app.AlertDialog;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.View;
import android.webkit.CookieManager;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceError;
import android.webkit.WebResourceResponse;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** A dedicated temporary official view. No JavaScript-to-native interface is exposed. */
final class ExamView {
    private static native String fetch();
    private static native void deliver(String reply);
    private static final String ACCOUNT = "https://passport2.chaoxing.com/mooc/accountManage";
    private static final String LIST = "https://mooc1-api.chaoxing.com/exam-ans/exam/test/examcode/examlist";
    private final Activity activity;
    private final FrameLayout root;
    private final WebView local;
    private final Handler main = new Handler(Looper.getMainLooper());
    private WebView exam;
    private LinearLayout bar;
    private String window = "";
    private String taskUrl;
    private boolean busy;
    private String stage = "";
    private JSONObject pending;
    private final int height;

    ExamView(Activity owner,FrameLayout root,WebView client) {
        activity=owner; this.root=root; local=client;
        height=Math.round(48*owner.getResources().getDisplayMetrics().density);
        main.post(poll);
    }
    private static boolean official(Uri u) {
        return u!=null && "https".equals(u.getScheme()) && u.getPort()==-1 && u.getUserInfo()==null &&
            ("mooc1-api.chaoxing.com".equals(u.getHost())||"mooc1.chaoxing.com".equals(u.getHost())) &&
            u.getPath()!=null && u.getPath().startsWith("/exam-ans/");
    }
    // Only the canonical Rust task_page address can become a group window.
    private static boolean isTaskUrl(String text){
        String action="(?:ForAnswer|AndAnsDetail)";
        String page="(?:stu/taskDetailStu"+action+"|notGroup/taskDetailStu"+action+"NotGroup)";
        return text.matches("https://mobilelearn[.]chaoxing[.]com/page/(?:renwu/"+page+"|renwuNew/"+page+"_new)"+
            "[?]activeId=[0-9]{1,24}&courseId=[0-9]{1,24}&classId=[0-9]{1,24}&fid=[0-9]{1,24}&returnType=3");
    }
    private static boolean taskCurrent(JSONObject job){
        return System.currentTimeMillis()/1000L < job.optLong("deadline",0);
    }
    private boolean matchesPage(String value){
        return value!=null && (taskUrl==null ? official(Uri.parse(value)) : taskUrl.equals(value));
    }
    private static void reply(JSONObject job, JSONObject value) {
        try {
            deliver(new JSONObject().put("window",job.getString("window")).put("id",job.getString("id")).put("result",value).toString());
        } catch(JSONException ignored) { /* Rust times out without data. */ }
    }
    private static JSONObject error() {
        try {return new JSONObject().put("code","OFFICIAL_REQUIRED");}catch(JSONException e){return new JSONObject();}
    }
    private static JSONObject rejected(){
        try {return new JSONObject().put("failed_before_open",true);}catch(JSONException e){return new JSONObject();}
    }
    private final Runnable poll = new Runnable() {
        @Override public void run(){
            if(activity.isDestroyed())return;
            try{
                if(!busy && activity.hasWindowFocus()){
                    String raw=fetch();
                    if(raw!=null) {
                        JSONObject job=new JSONObject(raw);
                        if("launch".equals(job.optString("kind")))launch(job);
                        else if("evaluate".equals(job.optString("kind")) && window.equals(job.optString("window"))
                            && pending==null && stage.equals(job.optString("purpose")))runPage(job);
                        else reply(job,error());
                    }
                }
            }catch(JSONException ignored){ /* Refuse incomplete requests. */ }
            main.postDelayed(this,320);
        }
    };
    private void launch(JSONObject job) throws JSONException {
        final String purpose=job.optString("purpose");
        final String target=job.optString("url");
        final boolean group="group".equals(purpose) && isTaskUrl(target) && taskCurrent(job) && !job.has("script");
        if(!window.isEmpty() || !ACCOUNT.equals(job.optString("account")) ||
            (!group && !("exam".equals(purpose) && LIST.equals(target)))){
            reply(job,rejected());return;
        }
        window=job.getString("window");
        taskUrl=group ? target : null;
        final String opened=window;
        pending=job;
        stage="account";
        exam=new WebView(activity);
        WebSettings settings=exam.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(false);
        settings.setGeolocationEnabled(false);
        settings.setAllowFileAccess(false);settings.setAllowContentAccess(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        settings.setCacheMode(WebSettings.LOAD_NO_CACHE);
        exam.setWebChromeClient(new WebChromeClient());
        exam.setWebViewClient(new WebViewClient(){
            @Override public boolean shouldOverrideUrlLoading(WebView view,WebResourceRequest request){
                if(!request.isForMainFrame())return false;
                String url=request.getUrl().toString();
                if(("account".equals(stage) && ACCOUNT.equals(url)) ||
                    (!"account".equals(stage) && !"verify".equals(stage) && matchesPage(url)))return false;
                if(pending!=null)main.post(()->{if(window.equals(opened)&&pending!=null)abort();});
                return true;
            }
            @Override public WebResourceResponse shouldInterceptRequest(WebView view,WebResourceRequest request){
                // shouldOverrideUrlLoading is skipped for POST and app-initiated loads.
                if(group && request.isForMainFrame()){
                    String url=request.getUrl().toString();
                    if(!target.equals(url) && !ACCOUNT.equals(url))
                        return new WebResourceResponse("text/plain","utf-8",null);
                }
                return null;
            }
            private void failGroup(WebView view,WebResourceRequest request){
                if(group && request.isForMainFrame() && view==exam && window.equals(opened) && pending!=null)abort();
            }
            @Override public void onReceivedError(WebView view,WebResourceRequest request,WebResourceError error){
                failGroup(view,request);
            }
            @Override public void onReceivedHttpError(WebView view,WebResourceRequest request,WebResourceResponse response){
                failGroup(view,request);
            }
            @Override public boolean onRenderProcessGone(WebView view,RenderProcessGoneDetail detail){
                if(view==exam && window.equals(opened)){
                    root.removeView(view);
                    exam=null;
                    view.destroy();
                    close();
                }
                return true;
            }
            @Override public void onPageFinished(WebView view,String url){
                if(!window.equals(opened)||pending==null||view!=exam||url==null||!url.equals(view.getUrl()))return;
                if(stage.equals("account")&&url.equals(ACCOUNT)){
                    stage="verify";
                    view.evaluateJavascript("document.querySelector('#uid')?.textContent.trim()",result->{
                        if(!window.equals(opened)||pending==null)return;
                        if(!ACCOUNT.equals(view.getUrl()) || (group && !taskCurrent(pending)) ||
                            pending.optString("uid").isEmpty() ||
                            !JSONObject.quote(pending.optString("uid")).equals(result)) {abort();return;}
                        stage=group ? "task" : "list";exam.loadUrl(target);
                    });
                }else if(stage.equals("task") && group && target.equals(url)){
                    stage="group";JSONObject source=pending;pending=null;
                    try{reply(source,new JSONObject().put("opened",true));}
                    catch(JSONException e){reply(source,error());}
                }else if(stage.equals("list")&&official(Uri.parse(url))&&Uri.parse(LIST).getPath().equals(Uri.parse(url).getPath())){
                    stage="exam";JSONObject source=pending;pending=null;
                    view.evaluateJavascript(source.optString("script"),result->{
                        if(!window.equals(opened))return;
                        try{
                            if(result!=null&&!"null".equals(result)&&!new JSONObject(result).optBoolean("clicked")){
                                reply(source,rejected());close();return;
                            }
                            reply(source,new JSONObject().put("clicked",true));
                        }catch(JSONException e){reply(source,error());}
                    });
                }
            }
        });
        bar=new LinearLayout(activity);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        Button toggle=new Button(activity);toggle.setText("返回客户端");
        Button close=new Button(activity);close.setText(group ? "关闭分组任务" : "关闭考试窗口");
        toggle.setOnClickListener(v->{
            final boolean wasVisible=local.getVisibility()!=View.VISIBLE;
            local.setVisibility(wasVisible?View.VISIBLE:View.INVISIBLE);
            exam.setVisibility(wasVisible?View.INVISIBLE:View.VISIBLE);
            toggle.setText(wasVisible ? (group ? "查看官方任务" : "查看官方试卷") : "返回客户端");
        });
        close.setOnClickListener(v->new AlertDialog.Builder(activity)
            .setTitle(group ? "关闭分组任务？" : "关闭考试窗口？")
            .setMessage(group ? "关闭不会替你提交，未保存的内容可能丢失。请先核对本人和小组的提交记录。" :
                "关闭不会替你保存或交卷，平台倒计时可能继续。请先核对考试记录。")
            .setNegativeButton("返回",null).setPositiveButton("关闭窗口",(d,i)->{
                if(window.equals(opened))close();
            }).show());
        bar.addView(toggle,new LinearLayout.LayoutParams(0,-1,1));
        bar.addView(close,new LinearLayout.LayoutParams(0,-1,1));
        FrameLayout.LayoutParams layout=new FrameLayout.LayoutParams(-1,-1);
        layout.topMargin=height;
        local.setLayoutParams(layout);
        local.setVisibility(View.INVISIBLE);
        root.addView(exam,layout);
        root.addView(bar,new FrameLayout.LayoutParams(-1,height));
        JSONArray rows=job.getJSONArray("cookies");
        job.remove("cookies");
        CookieManager jar=CookieManager.getInstance();
        jar.setAcceptThirdPartyCookies(exam,false);
        jar.removeAllCookies(done->{
            if(!window.equals(opened)||pending==null)return;
            setCookies(opened,rows,0);
        });
        main.postDelayed(()->{if(window.equals(opened)&&pending!=null)abort();},50000);
    }
    private void setCookies(String opened,JSONArray list,int i){
        if(!window.equals(opened)||pending==null)return;
        if(i==list.length()){exam.loadUrl(ACCOUNT);return;}
        JSONObject c=list.optJSONObject(i);
        if(c==null){abort();return;}
        String domain=c.optString("domain").replaceFirst("^\\.","");
        boolean site=taskUrl==null ? domain.equals("mooc1-api.chaoxing.com")||domain.equals("mooc1.chaoxing.com") :
            domain.equals("mobilelearn.chaoxing.com");
        if(!(domain.equals("chaoxing.com")||domain.equals("passport2.chaoxing.com")||site)){abort();return;}
        String cookie=c.optString("name")+"="+c.optString("value")+"; Secure; Path="+c.optString("path","/")+
            (c.optBoolean("hostOnly")?"":"; Domain=."+domain)+(c.optBoolean("httpOnly")?"; HttpOnly":"");
        CookieManager.getInstance().setCookie("https://"+domain+"/",cookie,ok->{
            if(!window.equals(opened)||pending==null)return;
            if(!ok && taskUrl!=null){abort();return;}
            setCookies(opened,list,i+1);
        });
    }
    private void runPage(JSONObject job){
        if(exam==null||!matchesPage(exam.getUrl())){reply(job,error());return;}
        String script=job.optString("script");
        String opened=window;
        if(taskUrl!=null){
            // The group adapter is synchronous. Do not expose even a temporary
            // results property to other scripts in the document.
            if(!exam.isShown()){reply(job,error());return;}
            busy=true;
            exam.evaluateJavascript(script,result->{
                if(!window.equals(opened))return;
                busy=false;
                if(result==null){reply(job,error());return;}
                try{reply(job,new JSONObject(result));}catch(JSONException e){reply(job,error());}
            });
            return;
        }
        String key=JSONObject.quote("axxt."+job.optString("id"));
        busy=true;
        long until=SystemClock.elapsedRealtime()+26000;
        // Android WebView's evaluateJavascript does not await Promises. The temporary
        // property is private to the current document and holds only the operation result.
        exam.evaluateJavascript("(()=>{const k="+key+";Promise.resolve("+script+").then(r=>window[k]=r,()=>window[k]={code:'OFFICIAL_REQUIRED'});return true})()",
            ignored->readPage(job,opened,key,until));
    }
    private void readPage(JSONObject job,String opened,String key,long until){
        if(!window.equals(opened))return;
        if(exam==null||!matchesPage(exam.getUrl())||SystemClock.elapsedRealtime()>=until){
            busy=false;reply(job,error());return;
        }
        exam.evaluateJavascript("(()=>{const k="+key+";let v=window[k];delete window[k];return v??null})()",result->{
            if(!window.equals(opened))return;
            if(result==null||result.equals("null")){main.postDelayed(()->readPage(job,opened,key,until),140);return;}
            busy=false;
            try{reply(job,new JSONObject(result));}catch(JSONException e){reply(job,error());}
        });
    }
    private void abort(){
        if(pending!=null)reply(pending,"task".equals(stage) ? error() : rejected());
        close();
    }
    private void close(){
        if(window.isEmpty())return;
        try{deliver(new JSONObject().put("event","closed").put("window",window).toString());}catch(JSONException ignored){}
        window="";stage="";pending=null;busy=false;taskUrl=null;
        if(exam!=null){exam.stopLoading();root.removeView(exam);exam.destroy();exam=null;}
        if(bar!=null)root.removeView(bar);
        bar=null;
        local.setLayoutParams(new FrameLayout.LayoutParams(-1,-1));
        local.setVisibility(View.VISIBLE);
        CookieManager.getInstance().removeAllCookies(null);
    }
    void destroy(){main.removeCallbacksAndMessages(null);close();}
}
