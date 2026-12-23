//! `libsw_ocr_jni.so` for the Android app's `SealworksOcrPlugin` (mobile/android/.../plugins): `nativeInit(modelsDir)`
//! and `nativeReadPage(png, words) -> String` (the JSON of [`sw_ocr_bridge::read_png`]). The plugin calls them on
//! its own worker thread. A failure throws `RuntimeException("<code>: <message>")`; a panic is caught and
//! thrown the same way as "failed", never unwound into the JVM. A Java exception a JNI call left pending (an
//! OutOfMemoryError) is thrown as it is instead.
//!
//! And for the scan flow's `object com.falconoon.sealworks.scan.ScanNative`: `nativeFindPaper(img) -> String`
//! ([`sw_ocr_bridge::find_paper_bytes`]) and `nativeFlatten(img, quad, clean, maxSide) -> ByteArray`
//! ([`sw_ocr_bridge::flatten_bytes`]), and `nativeFlattenLook(img, quad, look, bright, contrast, maxSide)`
//! ([`sw_ocr_bridge::flatten_look_bytes`]). None needs the OCR models or `nativeInit`; failures throw
//! `RuntimeException("failed: <message>")`.

use jni::objects::{JByteArray, JByteBuffer, JClass, JFloatArray, JObjectArray, JString};
use jni::sys::{jboolean, jbyteArray, jfloatArray, jint, jlong, jstring};
use jni::JNIEnv;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Throws `RuntimeException(msg)`, unless a JNI call on the way already left a Java exception pending (an
/// OutOfMemoryError making the result, say): that one is what the caller gets. Throwing over it would take more JNI
/// calls with an exception pending (finding RuntimeException's class), which ART's CheckJNI aborts the app for.
fn throw(env: &mut JNIEnv, msg: &str) {
    if env.exception_check().unwrap_or(true) {
        return;
    }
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

/// The read under way: lines found in the high half, read in the low half ([`sw_ocr_bridge::read_progress`]).
#[no_mangle]
pub extern "system" fn Java_com_falconoon_sealworks_plugins_SealworksOcrPlugin_nativeProgress(_env: JNIEnv, _class: JClass) -> jlong {
    let (read, found) = sw_ocr_bridge::read_progress();
    ((found as u64) << 32 | read as u64) as jlong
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

fn flatten_look(env: &mut JNIEnv, img: &JByteArray, quad: &JFloatArray, look: jint, bright: jint, contrast: jint, max_side: jint) -> Result<Vec<u8>, String> {
    let bytes = env.convert_byte_array(img).map_err(|e| format!("failed: {e}"))?;
    let n = env.get_array_length(quad).map_err(|e| format!("failed: {e}"))?;
    if n != 8 {
        return Err(format!("failed: the corners are {n} numbers, not 8"));
    }
    let mut q = [0f32; 8];
    env.get_float_array_region(quad, 0, &mut q).map_err(|e| format!("failed: {e}"))?;
    let max_side = u32::try_from(max_side).map_err(|_| format!("failed: maxSide {max_side} is out of range"))?;
    let look = u8::try_from(look).ok().and_then(sw_ocr_bridge::Look::from_code).ok_or_else(|| format!("failed: look {look} is not 0 to 3"))?;
    sw_ocr_bridge::flatten_look_bytes(&bytes, &q, look, bright.clamp(-50, 50) as i8, contrast.clamp(-50, 50) as i8, max_side).map_err(|e| e.to_string())
}

#[no_mangle]
pub extern "system" fn Java_com_falconoon_sealworks_scan_ScanNative_nativeFlattenLook(
    mut env: JNIEnv,
    _class: JClass,
    img: JByteArray,
    quad: JFloatArray,
    look: jint,
    bright: jint,
    contrast: jint,
    max_side: jint,
) -> jbyteArray {
    let r = catch_unwind(AssertUnwindSafe(|| flatten_look(&mut env, &img, &quad, look, bright, contrast, max_side))).unwrap_or_else(|_| Err("failed: the scanner stopped unexpectedly".into()));
    match r.and_then(|jpeg| env.byte_array_from_slice(&jpeg).map_err(|e| format!("failed: {e}"))) {
        Ok(a) => a.into_raw(),
        Err(m) => {
            throw(&mut env, &m);
            std::ptr::null_mut()
        }
    }
}

/// One preview frame (the planes are direct buffers, as android.media.Image's): `[light]`, or `[light, x0, y0 .. x3, y3]`
/// with the paper's corners in shares of the upright frame.
fn see(env: &mut JNIEnv, planes: [&JByteBuffer; 3], sizes: [jint; 5], turns: jint) -> Result<Vec<f32>, String> {
    let mut p: [&[u8]; 3] = [&[]; 3];
    for (slot, b) in p.iter_mut().zip(planes) {
        let at = env.get_direct_buffer_address(b).map_err(|e| format!("failed: {e}"))?;
        let len = env.get_direct_buffer_capacity(b).map_err(|e| format!("failed: {e}"))?;
        // the caller keeps the Image open for the whole call, so its planes stay where they are
        *slot = unsafe { std::slice::from_raw_parts(at, len) };
    }
    let n = |i: usize| usize::try_from(sizes[i]).map_err(|_| "failed: a negative size".to_string());
    let f = sw_ocr_bridge::live::Frame { y: p[0], u: p[1], v: p[2], w: n(0)?, h: n(1)?, y_stride: n(2)?, uv_stride: n(3)?, uv_step: n(4)?, turns: turns.rem_euclid(4) as u8 };
    let seen = sw_ocr_bridge::live::look(&f).ok_or("failed: the frame does not fit its sizes")?;
    Ok(std::iter::once(seen.light).chain(seen.quad.into_iter().flatten().flatten()).collect())
}

#[no_mangle]
pub extern "system" fn Java_com_falconoon_sealworks_scan_ScanNative_nativeSee(
    mut env: JNIEnv,
    _class: JClass,
    y: JByteBuffer,
    u: JByteBuffer,
    v: JByteBuffer,
    w: jint,
    h: jint,
    y_stride: jint,
    uv_stride: jint,
    uv_step: jint,
    turns: jint,
) -> jfloatArray {
    let r = catch_unwind(AssertUnwindSafe(|| see(&mut env, [&y, &u, &v], [w, h, y_stride, uv_stride, uv_step], turns)))
        .unwrap_or_else(|_| Err("failed: the scanner stopped unexpectedly".into()));
    let made = r.and_then(|v| {
        let a = env.new_float_array(v.len() as jint).map_err(|e| format!("failed: {e}"))?;
        env.set_float_array_region(&a, 0, &v).map_err(|e| format!("failed: {e}"))?;
        Ok(a)
    });
    match made {
        Ok(a) => a.into_raw(),
        Err(m) => {
            throw(&mut env, &m);
            std::ptr::null_mut()
        }
    }
}

#[cfg(test)]
mod tests {
    use jni::objects::{JByteArray, JClass, JFloatArray, JObject, JThrowable};
    use jni::sys::{jint, JavaVMInitArgs, JavaVMOption, JNI_OK, JNI_VERSION_1_8};
    use jni::{JNIEnv, JavaVM};

    /// libjvm of the JDK at JAVA_HOME, or the one /usr/libexec/java_home names.
    fn libjvm() -> Option<std::path::PathBuf> {
        let home = std::env::var_os("JAVA_HOME").map(std::path::PathBuf::from).or_else(|| {
            let out = std::process::Command::new("/usr/libexec/java_home").output().ok()?;
            out.status.success().then(|| std::path::PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
        })?;
        ["lib/server/libjvm.dylib", "lib/server/libjvm.so", "jre/lib/server/libjvm.so"].iter().map(|p| home.join(p)).find(|p| p.exists())
    }

    /// A JVM (one a process) with a small heap that JNI misuse is reported on (-Xcheck:jni: "JNI call made with
    /// exception pending", which ART's CheckJNI on a phone aborts the app for).
    fn jvm() -> JavaVM {
        let lib = Box::leak(Box::new(unsafe { libloading::Library::new(libjvm().expect("a JDK")) }.unwrap()));
        type Create = unsafe extern "system" fn(*mut *mut jni::sys::JavaVM, *mut *mut std::ffi::c_void, *mut std::ffi::c_void) -> jint;
        let create: libloading::Symbol<Create> = unsafe { lib.get(b"JNI_CreateJavaVM\0") }.unwrap();
        let mut opts: Vec<JavaVMOption> = [c"-Xrs", c"-Xcheck:jni", c"-Xmx24m", c"-XX:+UseSerialGC"]
            .iter()
            .map(|o| JavaVMOption { optionString: o.as_ptr() as *mut _, extraInfo: std::ptr::null_mut() })
            .collect();
        let mut args = JavaVMInitArgs { version: JNI_VERSION_1_8, nOptions: opts.len() as jint, options: opts.as_mut_ptr(), ignoreUnrecognized: 0 };
        let (mut vm, mut env) = (std::ptr::null_mut(), std::ptr::null_mut());
        assert_eq!(unsafe { create(&mut vm, &mut env, &mut args as *mut _ as *mut _) }, JNI_OK);
        unsafe { JavaVM::from_raw(vm) }.unwrap()
    }

    /// The exception the call left pending, taken off (nothing allocated: the heap may be full).
    fn take<'l>(env: &mut JNIEnv<'l>) -> Option<JThrowable<'l>> {
        if !env.exception_check().unwrap() {
            return None;
        }
        let e = env.exception_occurred().unwrap();
        env.exception_clear().unwrap();
        Some(e)
    }

    /// Its class name and message.
    fn describe(env: &mut JNIEnv, e: &JThrowable) -> (String, String) {
        let s = |env: &mut JNIEnv, o: JObject| -> String { if o.is_null() { String::new() } else { env.get_string(&o.into()).unwrap().into() } };
        let class = env.get_object_class(e).unwrap();
        let name = env.call_method(&class, "getName", "()Ljava/lang/String;", &[]).unwrap().l().unwrap();
        let msg = env.call_method(e, "getMessage", "()Ljava/lang/String;", &[]).unwrap().l().unwrap();
        (s(env, name), s(env, msg))
    }

    /// A 300 × 300 PNG of noise: its flattened JPEG is far larger than a few hundred bytes.
    fn noise() -> Vec<u8> {
        let mut x = 0x2545_f491u32;
        let img = image::RgbImage::from_fn(300, 300, |_, _| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            image::Rgb([x as u8, (x >> 8) as u8, (x >> 16) as u8])
        });
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    /// What the child process runs (it owns the JVM and its -Xcheck:jni output).
    fn child() {
        let vm = jvm();
        let mut env = vm.attach_current_thread_permanently().unwrap();
        let flatten = |env: &mut JNIEnv, img, quad| {
            let r = super::Java_com_falconoon_sealworks_scan_ScanNative_nativeFlatten(unsafe { env.unsafe_clone() }, JClass::from(JObject::null()), img, quad, 0, 2400);
            assert!(r.is_null());
        };
        // a failure in Rust: thrown as RuntimeException("failed: ..")
        let (img, quad) = (env.byte_array_from_slice(b"not an image").unwrap(), env.new_float_array(3).unwrap());
        flatten(&mut env, img, quad);
        let e = take(&mut env).expect("an exception");
        let (class, msg) = describe(&mut env, &e);
        assert_eq!(class, "java.lang.RuntimeException");
        assert!(msg.starts_with("failed: "), "{msg}");
        // the look entry point: a look the code does not know is thrown as an error string, not a panic
        for (look, want) in [(2, "failed: "), (7, "failed: look 7 is not 0 to 3")] {
            let (img, quad) = (env.byte_array_from_slice(b"not an image").unwrap(), env.new_float_array(8).unwrap());
            let r = super::Java_com_falconoon_sealworks_scan_ScanNative_nativeFlattenLook(unsafe { env.unsafe_clone() }, JClass::from(JObject::null()), img, quad, look, 0, 0, 2400);
            assert!(r.is_null());
            let e = take(&mut env).expect("an exception");
            let (class, msg) = describe(&mut env, &e);
            assert_eq!(class, "java.lang.RuntimeException");
            assert!(msg.starts_with(want), "{msg}");
        }
        // a failure in Java: the heap is filled, so the JPEG's byte[] can't be made and OutOfMemoryError is pending
        // when the call fails. That one reaches the caller, and nothing more is called on it.
        let img = env.byte_array_from_slice(&noise()).unwrap();
        let quad = env.new_float_array(8).unwrap();
        env.set_float_array_region(&quad, 0, &[0.0, 0.0, 300.0, 0.0, 300.0, 300.0, 0.0, 300.0]).unwrap();
        let (img, quad) = (env.new_global_ref(img).unwrap(), env.new_global_ref(quad).unwrap());
        let mut fill = Vec::new();
        let mut size = 1 << 20;
        while size >= 64 {
            match env.new_byte_array(size) {
                Ok(a) => {
                    fill.push(env.new_global_ref(&a).unwrap());
                    env.delete_local_ref(a).unwrap();
                }
                Err(_) => {
                    env.exception_clear().unwrap();
                    size /= 2;
                }
            }
        }
        let (img_ref, quad_ref) = unsafe { (JByteArray::from_raw(img.as_obj().as_raw()), JFloatArray::from_raw(quad.as_obj().as_raw())) };
        flatten(&mut env, img_ref, quad_ref);
        let e = take(&mut env);
        drop(fill); // room again to ask the exception what it is
        let got = e.map(|e| describe(&mut env, &e));
        assert_eq!(got.as_ref().map(|g| g.0.as_str()), Some("java.lang.OutOfMemoryError"), "{got:?}");
        println!("child: done");
    }

    /// A failure throws RuntimeException("failed: .."), unless a Java exception is already pending (a JNI call on the
    /// way failed with one): that one is what the caller gets, and no JNI call is made over it (looking up
    /// RuntimeException to throw it would be one; ART's CheckJNI aborts the app on that).
    #[test]
    fn a_pending_java_exception_is_not_thrown_over() {
        if std::env::var_os("SW_JNI_TEST_CHILD").is_some() {
            return child();
        }
        if libjvm().is_none() {
            eprintln!("skip: no JDK (libjvm) here");
            return;
        }
        let me = std::env::current_exe().unwrap();
        let out = std::process::Command::new(me)
            .args(["--exact", "tests::a_pending_java_exception_is_not_thrown_over", "--nocapture", "--test-threads=1"])
            .env("SW_JNI_TEST_CHILD", "1")
            .output()
            .unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success() && text.contains("child: done"), "{text}");
        assert!(!text.contains("exception pending"), "a JNI call was made with an exception pending:\n{text}");
    }
}
