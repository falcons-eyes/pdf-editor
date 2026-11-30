//! `libsw_ocr_jni.so` for the Android app's `SealworksOcrPlugin` (mobile/android/.../plugins): `nativeInit(modelsDir)`
//! and `nativeReadPage(png, words) -> String` (the JSON of [`sw_ocr_bridge::read_png`]). The plugin calls them on
//! its own worker thread. A failure throws `RuntimeException("<code>: <message>")`; a panic is caught and
//! thrown the same way as "failed", never unwound into the JVM.

use jni::objects::{JByteArray, JClass, JObjectArray, JString};
use jni::sys::jstring;
use jni::JNIEnv;
use std::panic::{catch_unwind, AssertUnwindSafe};

fn throw(env: &mut JNIEnv, msg: &str) {
    let _ = env.throw_new("java/lang/RuntimeException", msg);
}

#[no_mangle]
pub extern "system" fn Java_com_falconoon_sealworks_plugins_SealworksOcrPlugin_nativeInit(mut env: JNIEnv, _class: JClass, models_dir: JString) {
    match env.get_string(&models_dir) {
        Ok(s) => sw_ocr_bridge::init(Some(String::from(s).into())),
        Err(e) => throw(&mut env, &format!("models: bad folder name ({e})")),
    }
}

fn read(env: &mut JNIEnv, png: &JByteArray, words: &JObjectArray) -> Result<String, String> {
    let bytes = env.convert_byte_array(png).map_err(|e| format!("failed: {e}"))?;
    let n = env.get_array_length(words).map_err(|e| format!("failed: {e}"))?;
    let mut list = Vec::with_capacity(n as usize);
    for i in 0..n {
        let o = env.get_object_array_element(words, i).map_err(|e| format!("failed: {e}"))?;
        let s: String = env.get_string(&JString::from(o)).map_err(|e| format!("failed: {e}"))?.into();
        list.push(s);
    }
    sw_ocr_bridge::read_png(&bytes, &list).map_err(|e| e.to_string())
}

#[no_mangle]
pub extern "system" fn Java_com_falconoon_sealworks_plugins_SealworksOcrPlugin_nativeReadPage(mut env: JNIEnv, _class: JClass, png: JByteArray, words: JObjectArray) -> jstring {
    let r = catch_unwind(AssertUnwindSafe(|| read(&mut env, &png, &words))).unwrap_or_else(|_| Err("failed: the reader stopped unexpectedly".into()));
    match r.and_then(|json| env.new_string(json).map_err(|e| format!("failed: {e}"))) {
        Ok(s) => s.into_raw(),
        Err(m) => {
            throw(&mut env, &m);
            std::ptr::null_mut()
        }
    }
}
