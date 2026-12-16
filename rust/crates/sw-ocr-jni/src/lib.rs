//! `libsw_ocr_jni.so` for the Android app's `SealworksOcrPlugin` (mobile/android/.../plugins): `nativeInit(modelsDir)`
//! and `nativeReadPage(png, words) -> String` (the JSON of [`sw_ocr_bridge::read_png`]). The plugin calls them on
//! its own worker thread. A failure throws `RuntimeException("<code>: <message>")`; a panic is caught and
//! thrown the same way as "failed", never unwound into the JVM.
//!
//! And for the scan flow's `object com.falconoon.sealworks.scan.ScanNative`: `nativeFindPaper(img) -> String`
//! ([`sw_ocr_bridge::find_paper_bytes`]) and `nativeFlatten(img, quad, clean, maxSide) -> ByteArray`
//! ([`sw_ocr_bridge::flatten_bytes`]). Neither needs the OCR models or `nativeInit`; failures throw
//! `RuntimeException("failed: <message>")`.

use jni::objects::{JByteArray, JClass, JFloatArray, JObjectArray, JString};
use jni::sys::{jboolean, jbyteArray, jint, jstring};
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

#[no_mangle]
pub extern "system" fn Java_com_falconoon_sealworks_scan_ScanNative_nativeFindPaper(mut env: JNIEnv, _class: JClass, img: JByteArray) -> jstring {
    let r = catch_unwind(AssertUnwindSafe(|| {
        let bytes = env.convert_byte_array(&img).map_err(|e| format!("failed: {e}"))?;
        sw_ocr_bridge::find_paper_bytes(&bytes).map_err(|e| e.to_string())
    }))
    .unwrap_or_else(|_| Err("failed: the scanner stopped unexpectedly".into()));
    match r.and_then(|json| env.new_string(json).map_err(|e| format!("failed: {e}"))) {
        Ok(s) => s.into_raw(),
        Err(m) => {
            throw(&mut env, &m);
            std::ptr::null_mut()
        }
    }
}

fn flatten(env: &mut JNIEnv, img: &JByteArray, quad: &JFloatArray, clean: bool, max_side: jint) -> Result<Vec<u8>, String> {
    let bytes = env.convert_byte_array(img).map_err(|e| format!("failed: {e}"))?;
    let n = env.get_array_length(quad).map_err(|e| format!("failed: {e}"))?;
    if n != 8 {
        return Err(format!("failed: the corners are {n} numbers, not 8"));
    }
    let mut q = [0f32; 8];
    env.get_float_array_region(quad, 0, &mut q).map_err(|e| format!("failed: {e}"))?;
    let max_side = u32::try_from(max_side).map_err(|_| format!("failed: maxSide {max_side} is out of range"))?;
    sw_ocr_bridge::flatten_bytes(&bytes, &q, clean, max_side).map_err(|e| e.to_string())
}

#[no_mangle]
pub extern "system" fn Java_com_falconoon_sealworks_scan_ScanNative_nativeFlatten(
    mut env: JNIEnv,
    _class: JClass,
    img: JByteArray,
    quad: JFloatArray,
    clean: jboolean,
    max_side: jint,
) -> jbyteArray {
    let r = catch_unwind(AssertUnwindSafe(|| flatten(&mut env, &img, &quad, clean != 0, max_side))).unwrap_or_else(|_| Err("failed: the scanner stopped unexpectedly".into()));
    match r.and_then(|jpeg| env.byte_array_from_slice(&jpeg).map_err(|e| format!("failed: {e}"))) {
        Ok(a) => a.into_raw(),
        Err(m) => {
            throw(&mut env, &m);
            std::ptr::null_mut()
        }
    }
}
