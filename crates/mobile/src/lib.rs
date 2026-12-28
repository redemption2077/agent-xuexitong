//! Native apps receive a loopback URL, never an account cookie.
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
