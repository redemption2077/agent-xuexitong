//! The local UI receives only a loopback URL. Official exam and group views use a separate, private in-process transport.
//! Single process, one server and one private data root per installation.
use axxt::{Host, Options};
use axxt_core::{Core, Paths, Problem, random_id};
use std::{path::PathBuf, sync::OnceLock, time::Duration};

pub fn start(path: PathBuf, demo: bool) -> Option<String> {
    static HOST: OnceLock<Option<String>> = OnceLock::new();
    HOST.get_or_init(|| {
        let (send, recv) = std::sync::mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("axxt-host".into())
            .spawn(move || {
                let result = || -> Result<(), Problem> {
                    let engine = if demo {
                        Core::demo()?
                    } else {
                        Core::new(Paths::new(path.join("account"), path.join("downloads"))?)
                    };
                    let rt = tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(2)
                        .enable_all()
                        .build()?;
                    rt.block_on(async move {
                        let host = Host::bind(
                            engine,
                            ([127, 0, 0, 1], 0).into(),
                            random_id()?,
                            Options {
                                embedded: true,
                                ..Default::default()
                            },
                        )
                        .await?;
                        if send.send(host.private_url()).is_ok() {
                            host.run().await?;
                        }
                        Ok(())
                    })
                };
                let _ = result();
            })
            .ok()?;
        recv.recv_timeout(Duration::from_secs(15)).ok()
    })
    .clone()
}

#[cfg(target_os = "ios")]
mod ios {
    use std::{
        ffi::{CStr, CString, c_char},
        ptr,
        sync::OnceLock,
    };
    /// The caller must release the returned string with axxt_exam_free.
    #[unsafe(no_mangle)]
    pub extern "C" fn axxt_login_fetch() -> *mut c_char {
        axxt_core::login_request()
            .and_then(|s| CString::new(s).ok())
            .map_or(ptr::null_mut(), CString::into_raw)
    }

    /// # Safety
    /// Arguments point to valid NUL-terminated strings until this call returns.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn axxt_login_closed(id: *const c_char, data: *const c_char) {
        if !id.is_null()
            && !data.is_null()
            && let Ok(id) = unsafe { CStr::from_ptr(id) }.to_str()
            && let Ok(data) = unsafe { CStr::from_ptr(data) }.to_str()
        {
            axxt_core::login_closed(id, data);
        }
    }
    /// The caller must release each non-null result once with axxt_exam_free.
    #[unsafe(no_mangle)]
    pub extern "C" fn axxt_exam_fetch() -> *mut c_char {
        axxt_core::exam_request()
            .and_then(|s| CString::new(s).ok())
            .map_or(ptr::null_mut(), CString::into_raw)
    }
    /// # Safety
    /// The pointer must be a fresh result of axxt_exam_fetch or null.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn axxt_exam_free(p: *mut c_char) {
        if !p.is_null() {
            drop(unsafe { CString::from_raw(p) });
        }
    }
    /// # Safety
    /// input points to a valid NUL-terminated string for the duration of this call.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn axxt_exam_deliver(input: *const c_char) {
        if !input.is_null()
            && let Ok(s) = unsafe { CStr::from_ptr(input) }.to_str()
        {
            axxt_core::exam_reply(s);
        }
    }
    /// # Safety
    /// path must be a valid NUL-terminated UTF-8 C string for the duration of the call.
    /// The result is borrowed from the process. The caller must not free it.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn axxt_start(path: *const c_char, demo: bool) -> *const c_char {
        static URL: OnceLock<Option<CString>> = OnceLock::new();
        if path.is_null() {
            return ptr::null();
        }
        let url = URL.get_or_init(|| {
            let root = unsafe { CStr::from_ptr(path) }.to_str().ok()?;
            CString::new(super::start(root.into(), demo)?).ok()
        });
        url.as_ref().map_or(ptr::null(), |s| s.as_ptr())
    }
}

#[cfg(target_os = "android")]
mod android {
    use jni::{
        JNIEnv,
        objects::{JClass, JString},
        sys::{jboolean, jstring},
    };
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_org_axxt_client_SignInPane_fetch(
        env: JNIEnv<'_>,
        _class: JClass<'_>,
    ) -> jstring {
        axxt_core::login_request()
            .and_then(|s| env.new_string(s).ok())
            .map_or(std::ptr::null_mut(), |s| s.into_raw())
    }
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_org_axxt_client_SignInPane_closed(
        mut env: JNIEnv<'_>,
        _class: JClass<'_>,
        id: JString<'_>,
        data: JString<'_>,
    ) {
        if let Ok(s) = env.get_string(&id) {
            let ticket: String = s.into();
            if let Ok(s) = env.get_string(&data) {
                let text: String = s.into();
                axxt_core::login_closed(&ticket, &text);
            } else {
                axxt_core::login_closed(&ticket, "");
            }
        }
    }
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_org_axxt_client_ExamView_fetch(
        env: JNIEnv<'_>,
        _class: JClass<'_>,
    ) -> jstring {
        axxt_core::exam_request()
            .and_then(|v| env.new_string(v).ok())
            .map_or(std::ptr::null_mut(), |v| v.into_raw())
    }
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_org_axxt_client_ExamView_deliver(
        mut env: JNIEnv<'_>,
        _class: JClass<'_>,
        input: JString<'_>,
    ) {
        if let Ok(v) = env.get_string(&input) {
            let s: String = v.into();
            axxt_core::exam_reply(&s);
        }
    }
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_org_axxt_client_MainActivity_start(
        mut env: JNIEnv<'_>,
        _class: JClass<'_>,
        path: JString<'_>,
        demo: jboolean,
    ) -> jstring {
        let result = || -> Option<jstring> {
            let root: String = env.get_string(&path).ok()?.into();
            let url = super::start(root.into(), demo != 0)?;
            Some(env.new_string(url).ok()?.into_raw())
        };
        let mut result = result;
        result().unwrap_or(std::ptr::null_mut())
    }
}
