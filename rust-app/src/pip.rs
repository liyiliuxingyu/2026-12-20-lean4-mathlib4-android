//! Pure-Rust Picture-in-Picture keep-alive.
//!
//! Android kills backgrounded apps aggressively (ColorOS kills even whitelisted
//! apps), which discards the warm \`lean --server\` process and forces a ~60 s
//! mathlib4 reload on the next launch. Android 12+ lets an activity auto-enter
//! Picture-in-Picture when the user goes Home; a PiP activity stays visible and
//! alive, so the Lean server stays warm. This is done with raw JNI calls to the
//! framework - no Java/Kotlin code and no extra dependencies beyond jni-sys.

#[cfg(target_os = "android")]
pub fn set_auto_enter(
    app: &winit::platform::android::activity::AndroidApp,
    enabled: bool,
) -> Result<(), String> {
    use std::ffi::{c_void, CString};
    use std::ptr;

    // app.vm_as_ptr() returns JNI's JavaVM* (a pointer to the JavaVM handle);
    // dereference once to get the invoke-interface table.
    let vm_ptr = app.vm_as_ptr() as *mut jni_sys::JavaVM;
    let activity = app.activity_as_ptr() as jni_sys::jobject;
    if vm_ptr.is_null() || activity.is_null() {
        return Err("missing JVM or activity".into());
    }
    let vm = unsafe { *vm_ptr };
    if vm.is_null() {
        return Err("null JavaVM handle".into());
    }

    unsafe {
        let inv = &(*vm).v1_2;
        let mut env_ptr: *mut c_void = ptr::null_mut();
        let attach = inv.AttachCurrentThread;
        if attach(vm_ptr, &mut env_ptr, ptr::null_mut()) != 0 || env_ptr.is_null() {
            return Err("AttachCurrentThread failed".into());
        }
        // Keep the native thread attached for the lifetime of the process.
        let env = env_ptr as *mut jni_sys::JNIEnv;
        let api = &(**env).v1_2;

        let cstr = |s: &str| CString::new(s).expect("jni cstring");
        let clear = || {
            if (api.ExceptionCheck)(env) == jni_sys::JNI_TRUE {
                (api.ExceptionClear)(env);
            }
        };

        // Picture-in-picture auto-enter needs Android 12 (API 31).
        let version_cls = (api.FindClass)(env, cstr("android/os/Build$VERSION").as_ptr());
        if version_cls.is_null() {
            clear();
            return Err("android.os.Build$VERSION not found".into());
        }
        let sdk_fid = (api.GetStaticFieldID)(env, version_cls, cstr("SDK_INT").as_ptr(), cstr("I").as_ptr());
        if sdk_fid.is_null() {
            clear();
            (api.DeleteLocalRef)(env, version_cls);
            return Err("SDK_INT not found".into());
        }
        let sdk = (api.GetStaticIntField)(env, version_cls, sdk_fid);
        (api.DeleteLocalRef)(env, version_cls);
        if sdk < 31 {
            return Err(format!("auto-enter PiP requires Android 12+ (SDK {sdk})"));
        }

        // Build PictureInPictureParams with setAutoEnterEnabled(enabled).
        let builder_cls = (api.FindClass)(env, cstr("android/app/PictureInPictureParams$Builder").as_ptr());
        if builder_cls.is_null() {
            clear();
            return Err("PictureInPictureParams$Builder not found".into());
        }
        let result = (|| -> Result<(), String> {
            let ctor = (api.GetMethodID)(env, builder_cls, cstr("<init>").as_ptr(), cstr("()V").as_ptr());
            let set_auto = (api.GetMethodID)(
                env,
                builder_cls,
                cstr("setAutoEnterEnabled").as_ptr(),
                cstr("(Z)Landroid/app/PictureInPictureParams$Builder;").as_ptr(),
            );
            let build = (api.GetMethodID)(
                env,
                builder_cls,
                cstr("build").as_ptr(),
                cstr("()Landroid/app/PictureInPictureParams;").as_ptr(),
            );
            if ctor.is_null() || set_auto.is_null() || build.is_null() {
                clear();
                return Err("PiP builder methods not available".into());
            }
            let builder = (api.NewObjectA)(env, builder_cls, ctor, ptr::null());
            if builder.is_null() {
                clear();
                return Err("new PictureInPictureParams.Builder failed".into());
            }
            let arg = jni_sys::jvalue { z: enabled };
            let builder2 = (api.CallObjectMethodA)(env, builder, set_auto, &arg);
            if (api.ExceptionCheck)(env) == jni_sys::JNI_TRUE {
                clear();
                (api.DeleteLocalRef)(env, builder);
                return Err("setAutoEnterEnabled threw".into());
            }
            let builder_use = if builder2.is_null() { builder } else { builder2 };
            let params = (api.CallObjectMethodA)(env, builder_use, build, ptr::null());
            if params.is_null() || (api.ExceptionCheck)(env) == jni_sys::JNI_TRUE {
                clear();
                (api.DeleteLocalRef)(env, builder);
                if !builder2.is_null() && builder2 != builder { (api.DeleteLocalRef)(env, builder2); }
                return Err("build PiP params failed".into());
            }
            let activity_cls = (api.GetObjectClass)(env, activity);
            let set_params = (api.GetMethodID)(
                env,
                activity_cls,
                cstr("setPictureInPictureParams").as_ptr(),
                cstr("(Landroid/app/PictureInPictureParams;)V").as_ptr(),
            );
            if set_params.is_null() {
                clear();
                (api.DeleteLocalRef)(env, activity_cls);
                (api.DeleteLocalRef)(env, params);
                (api.DeleteLocalRef)(env, builder);
                if !builder2.is_null() && builder2 != builder { (api.DeleteLocalRef)(env, builder2); }
                return Err("setPictureInPictureParams not found".into());
            }
            let parg = jni_sys::jvalue { l: params };
            (api.CallVoidMethodA)(env, activity, set_params, &parg);
            let threw = (api.ExceptionCheck)(env) == jni_sys::JNI_TRUE;
            if threw {
                (api.ExceptionClear)(env);
            }
            (api.DeleteLocalRef)(env, activity_cls);
            (api.DeleteLocalRef)(env, params);
            (api.DeleteLocalRef)(env, builder);
            if !builder2.is_null() && builder2 != builder { (api.DeleteLocalRef)(env, builder2); }
            if threw {
                return Err("setPictureInPictureParams threw".into());
            }
            Ok(())
        })();
        (api.DeleteLocalRef)(env, builder_cls);
        result
    }
}
