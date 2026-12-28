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
                        else if("evaluate".equals(job.optString("kind")) && window.equals(job.optString("window")))runPage(job);
                        else reply(job,error());
                    }
                }
            }catch(JSONException ignored){ /* Refuse incomplete requests. */ }
            main.postDelayed(this,320);
        }
    };
    private void launch(JSONObject job) throws JSONException {
        if(!window.isEmpty()||!LIST.equals(job.optString("url"))||!ACCOUNT.equals(job.optString("account"))){
            reply(job,rejected());return;
        }
        window=job.getString("window");
        final String opened=window;
        pending=job;
        stage="account";
        exam=new WebView(activity);
        WebSettings settings=exam.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(false);
        settings.setAllowFileAccess(false);settings.setAllowContentAccess(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        settings.setCacheMode(WebSettings.LOAD_NO_CACHE);
        exam.setWebChromeClient(new WebChromeClient());
        exam.setWebViewClient(new WebViewClient(){
            @Override public boolean shouldOverrideUrlLoading(WebView view,WebResourceRequest request){
                if(!request.isForMainFrame())return false;
                if(official(request.getUrl())||("account".equals(stage)&&ACCOUNT.equals(request.getUrl().toString())))return false;
                if(pending!=null)main.post(()->{if(window.equals(opened)&&pending!=null)abort();});
                return true;
            }
            @Override public void onPageFinished(WebView view,String url){
                if(!window.equals(opened)||pending==null||view!=exam)return;
                if(stage.equals("account")&&url.equals(ACCOUNT)){
                    stage="verify";
                    view.evaluateJavascript("document.querySelector('#uid')?.textContent.trim()",result->{
                        if(!window.equals(opened)||pending==null)return;
                        if(!JSONObject.quote(pending.optString("uid")).equals(result)) {abort();return;}
                        stage="list";exam.loadUrl(LIST);
                    });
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
        Button close=new Button(activity);close.setText("关闭考试窗口");
        toggle.setOnClickListener(v->{
            final boolean wasVisible=local.getVisibility()!=View.VISIBLE;
            local.setVisibility(wasVisible?View.VISIBLE:View.INVISIBLE);
            exam.setVisibility(wasVisible?View.INVISIBLE:View.VISIBLE);
            toggle.setText(wasVisible?"查看官方试卷":"返回客户端");
        });
        close.setOnClickListener(v->new AlertDialog.Builder(activity)
            .setTitle("关闭考试窗口？").setMessage("关闭不会替你保存或交卷，平台倒计时可能继续。请先核对考试记录。")
            .setNegativeButton("返回",null).setPositiveButton("关闭窗口",(d,i)->close()).show());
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
        if(!(domain.equals("chaoxing.com")||domain.equals("passport2.chaoxing.com")||
             domain.equals("mooc1-api.chaoxing.com")||domain.equals("mooc1.chaoxing.com"))){abort();return;}
        String cookie=c.optString("name")+"="+c.optString("value")+"; Secure; Path="+c.optString("path","/")+
            (c.optBoolean("hostOnly")?"":"; Domain=."+domain)+(c.optBoolean("httpOnly")?"; HttpOnly":"");
        CookieManager.getInstance().setCookie("https://"+domain+"/",cookie,ok->setCookies(opened,list,i+1));
    }
    private void runPage(JSONObject job){
        if(exam==null||exam.getUrl()==null||!official(Uri.parse(exam.getUrl()))){reply(job,error());return;}
        String key=JSONObject.quote("axxt."+job.optString("id"));
        String script=job.optString("script");
        String opened=window;
        busy=true;
        long until=SystemClock.elapsedRealtime()+26000;
        // Android WebView's evaluateJavascript does not await Promises. The temporary
        // property is private to the current document and holds only the operation result.
        exam.evaluateJavascript("(()=>{const k="+key+";Promise.resolve("+script+").then(r=>window[k]=r,()=>window[k]={code:'OFFICIAL_REQUIRED'});return true})()",
            ignored->readPage(job,opened,key,until));
    }
    private void readPage(JSONObject job,String opened,String key,long until){
        if(!window.equals(opened))return;
        if(exam==null||exam.getUrl()==null||!official(Uri.parse(exam.getUrl()))||SystemClock.elapsedRealtime()>=until){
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
        if(pending!=null)reply(pending,rejected());
        close();
    }
    private void close(){
        if(window.isEmpty())return;
        try{deliver(new JSONObject().put("event","closed").put("window",window).toString());}catch(JSONException ignored){}
        window="";stage="";pending=null;busy=false;
        if(exam!=null){exam.stopLoading();root.removeView(exam);exam.destroy();exam=null;}
        if(bar!=null)root.removeView(bar);
        bar=null;
        local.setLayoutParams(new FrameLayout.LayoutParams(-1,-1));
        local.setVisibility(View.VISIBLE);
        CookieManager.getInstance().removeAllCookies(null);
    }
    void destroy(){main.removeCallbacksAndMessages(null);close();}
}
