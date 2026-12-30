package org.axxt.client;

import android.app.Activity;
import android.app.AlertDialog;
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
    private static final String ACCOUNT = OfficialPage.ACCOUNT;
    private static final String LIST = OfficialPage.LIST;
    private final Activity activity;
    private final FrameLayout root;
    private final WebView local;
    private final Handler main = new Handler(Looper.getMainLooper());
    private WebView exam;
    private LinearLayout bar;
    private Button switcher;
    private String window = "";
    private volatile OfficialPage page;
    private boolean busy;
    private String stage = "";
    private JSONObject pending;
    private final int height;

    ExamView(Activity owner,FrameLayout root,WebView client) {
        activity=owner; this.root=root; local=client;
        height=Math.round(48*owner.getResources().getDisplayMetrics().density);
        main.post(poll);
    }
    private static boolean taskCurrent(JSONObject job){
        return System.currentTimeMillis()/1000L < job.optLong("deadline",0);
    }
    private boolean matchesPage(String value){
        OfficialPage current=page;
        return current!=null && current.allows(value);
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
    private void reveal(){
        if(switcher==null||switcher.isEnabled())return;
        exam.setVisibility(View.VISIBLE);
        switcher.setEnabled(true);
        switcher.setText("返回客户端");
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
                        else if(page!=null && window.equals(job.optString("window")) && page.purpose.equals(job.optString("purpose"))){
                            if("close".equals(job.optString("kind")) && page.closable)close();
                            else if("navigate".equals(job.optString("kind")) && pending==null && "study".equals(stage))navigate(job);
                            else if("evaluate".equals(job.optString("kind")) && pending==null && stage.equals(page.purpose) && page.scripted)runPage(job);
                            else reply(job,error());
                        }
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
        final OfficialPage entry=OfficialPage.create(purpose,target);
        final boolean paper="exam".equals(purpose);
        if(!window.isEmpty() || !ACCOUNT.equals(job.optString("account")) || entry==null ||
            (!paper && (!taskCurrent(job) || job.has("script")))){
            reply(job,rejected());return;
        }
        window=job.getString("window");
        page=entry;
        final String opened=window;
        pending=job;
        stage="account";
        exam=new WebView(activity);
        // Never flash the account-verification page before identity is known.
        exam.setVisibility(View.INVISIBLE);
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
                if(!paper && request.isForMainFrame()){
                    String url=request.getUrl().toString();
                    if(!matchesPage(url) && !ACCOUNT.equals(url))
                        return new WebResourceResponse("text/plain","utf-8",null);
                }
                return null;
            }
            private void failPage(WebView view,WebResourceRequest request){
                if(!paper && request.isForMainFrame() && view==exam && window.equals(opened) && pending!=null)abort();
            }
            @Override public void onReceivedError(WebView view,WebResourceRequest request,WebResourceError error){
                failPage(view,request);
            }
            @Override public void onReceivedHttpError(WebView view,WebResourceRequest request,WebResourceResponse response){
                failPage(view,request);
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
                    view.evaluateJavascript("document.querySelectorAll('#uid').length===1 && document.querySelector('#uid').textContent.trim()",result->{
                        if(!window.equals(opened)||pending==null)return;
                        if(!ACCOUNT.equals(view.getUrl()) || (!paper && !taskCurrent(pending)) ||
                            pending.optString("uid").isEmpty() ||
                            !JSONObject.quote(pending.optString("uid")).equals(result)) {abort();return;}
                        if("profile".equals(purpose)){
                            stage="profile";JSONObject source=pending;pending=null;
                            reveal();
                            long delay=Math.max(0L,source.optLong("deadline")*1000L-System.currentTimeMillis());
                            main.postDelayed(()->{if(window.equals(opened))close();},delay);
                            try{reply(source,new JSONObject().put("opened",true));}
                            catch(JSONException e){reply(source,error());}
                            return;
                        }
                        switcher.setText("正在打开页面…");
                        stage=paper ? "list" : "task";exam.loadUrl(target);
                    });
                }else if(stage.equals("task") && !paper && matchesPage(url)){
                    stage=purpose;JSONObject source=pending;pending=null;
                    reveal();
                    try{reply(source,new JSONObject().put("opened",true));}
                    catch(JSONException e){reply(source,error());}
                }else if(paper && matchesPage(url) &&
                         java.net.URI.create(LIST).getPath().equals(java.net.URI.create(url).getPath())){
                    if(stage.equals("locating"))stage="filterLoaded";
                    else if(stage.equals("list") || stage.equals("filtered"))
                        selectExam(view,pending,stage.equals("filtered"));
                }
            }
        });
        bar=new LinearLayout(activity);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        Button toggle=new Button(activity);toggle.setText("正在核对账号…");toggle.setEnabled(false);
        switcher=toggle;
        Button close=new Button(activity);close.setText("关闭"+entry.name);
        toggle.setOnClickListener(v->{
            final boolean wasVisible=local.getVisibility()!=View.VISIBLE;
            local.setVisibility(wasVisible?View.VISIBLE:View.INVISIBLE);
            exam.setVisibility(wasVisible?View.INVISIBLE:View.VISIBLE);
            if("study".equals(purpose)){
                if(wasVisible)exam.onPause();else exam.onResume();
            }
            toggle.setText(wasVisible ? (paper ? "查看官方试卷" : "查看"+entry.name) : "返回客户端");
        });
        close.setOnClickListener(v->new AlertDialog.Builder(activity)
            .setTitle("关闭"+entry.name+"？").setMessage(entry.warning())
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
        main.postDelayed(()->{if(window.equals(opened)&&pending==job)abort();},50000);
    }
    // A search may cause one more main-frame load. Its script can only
    // check the filter and select the exact row, never submit another search.
    private void selectExam(WebView view,JSONObject source,boolean filtered){
        String script=source.optString(filtered ? "filtered_script" : "script");
        String url=view.getUrl();
        if(script.isEmpty() || url==null || !matchesPage(url) ||
           !java.net.URI.create(LIST).getPath().equals(java.net.URI.create(url).getPath())){
            abort();return;
        }
        stage=filtered ? "entering" : "locating";
        reveal();
        view.evaluateJavascript(script,result->{
            if(view!=exam || pending!=source)return;
            try{
                JSONObject value=result==null || "null".equals(result) ? new JSONObject() : new JSONObject(result);
                if(!filtered && Boolean.TRUE.equals(value.opt("searching"))){
                    if(stage.equals("filterLoaded"))selectExam(view,source,true);
                    else stage="filtered";
                    return;
                }
                if(Boolean.FALSE.equals(value.opt("clicked"))){abort();return;}
                stage="exam";pending=null;
                reply(source,new JSONObject().put("clicked",Boolean.TRUE.equals(value.opt("clicked"))));
            }catch(JSONException e){
                stage="exam";pending=null;reply(source,error());
            }
        });
    }
    private void setCookies(String opened,JSONArray list,int i){
        if(!window.equals(opened)||pending==null)return;
        if(i==list.length()){exam.loadUrl(ACCOUNT);return;}
        JSONObject c=list.optJSONObject(i);
        if(c==null){abort();return;}
        String domain=c.optString("domain").replaceFirst("^\\.","");
        if(!page.acceptsCookie(domain)){abort();return;}
        String cookie=c.optString("name")+"="+c.optString("value")+"; Secure; Path="+c.optString("path","/")+
            (c.optBoolean("hostOnly")?"":"; Domain=."+domain)+(c.optBoolean("httpOnly")?"; HttpOnly":"");
        CookieManager.getInstance().setCookie("https://"+domain+"/",cookie,ok->{
            if(!window.equals(opened)||pending==null)return;
            if(!ok && !"exam".equals(page.purpose)){abort();return;}
            setCookies(opened,list,i+1);
        });
    }
    private void navigate(JSONObject job) throws JSONException {
        OfficialPage next=page.nextCard(job.optString("url"));
        if(next==null){reply(job,error());return;}
        if(!exam.isShown() && switcher!=null)switcher.performClick();
        if(!exam.isShown()){reply(job,new JSONObject().put("hidden",true));return;}
        page=next;pending=job;stage="task";
        exam.loadUrl(next.address);
        main.postDelayed(()->{if(pending==job)abort();},22000);
    }
    private void runPage(JSONObject job) throws JSONException {
        if(exam==null||!matchesPage(exam.getUrl())){reply(job,error());return;}
        String script=job.optString("script");
        String opened=window;
        if(!"exam".equals(stage) && !exam.isShown()){
            reply(job,new JSONObject().put("result","blocked").put("hidden",true));return;
        }
        if("study".equals(stage)){
            // The study adapter is synchronous. Do not expose
            // temporary results to other scripts in the document.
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
        close(pending,"task".equals(stage) ? error() : rejected());
    }
    private void close(){close(null,null);}
    private void close(JSONObject source,JSONObject response){
        if(window.isEmpty())return;
        final String closed=window;
        window="";stage="";pending=null;busy=false;page=null;
        if(exam!=null){exam.stopLoading();root.removeView(exam);exam.destroy();exam=null;}
        if(bar!=null)root.removeView(bar);
        bar=null;switcher=null;
        local.setLayoutParams(new FrameLayout.LayoutParams(-1,-1));
        local.setVisibility(View.VISIBLE);
        // A login request must not inherit cookies or race the asynchronous
        // cleanup. Rust releases its reservation only after this callback.
        CookieManager.getInstance().removeAllCookies(done->{
            if(source!=null)reply(source,response);
            try{deliver(new JSONObject().put("event","closed").put("window",closed).toString());}catch(JSONException ignored){}
        });
    }
    void destroy(){main.removeCallbacksAndMessages(null);close();}
}
