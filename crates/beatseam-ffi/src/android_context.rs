//! cpal's Android backend asks the Java side questions through `ndk-context`, which a plain app (not a
//! `NativeActivity`) has to fill in itself. Kotlin calls this once, before creating the core.

use jni::JNIEnv;
use jni::objects::{JClass, JObject};

#[unsafe(no_mangle)]
pub extern "system" fn Java_tf_went_beatseam_compose_NativeContext_initialize<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    context: JObject<'local>,
) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let (Ok(vm), Ok(global)) = (env.get_java_vm(), env.new_global_ref(context)) else { return };
        // SAFETY: the VM outlives the process, and the global reference is leaked below so the context does too.
        unsafe { ndk_context::initialize_android_context(vm.get_java_vm_pointer().cast(), global.as_obj().as_raw().cast()) };
        std::mem::forget(global);
    });
}
