//! Utilidades específicas de Android: acceso al `Context` y a los assets del APK vía JNI.

#[cfg(target_os = "android")]
mod imp {
    use jni::objects::{JByteArray, JObject, JObjectArray, JString};
    use std::path::PathBuf;

    type JniResult<T> = Result<T, String>;

    /// Ejecuta `f` con un `JNIEnv` adjunto al hilo actual y el `Context` de la app.
    fn with_context<T>(
        f: impl FnOnce(&mut jni::JNIEnv<'_>, &JObject<'_>) -> JniResult<T>,
    ) -> JniResult<T> {
        let ctx = ndk_context::android_context();
        // SAFETY: tao/wry inicializan el contexto de Android antes de ejecutar `setup`.
        let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| e.to_string())?;
        let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
        // SAFETY: `context()` es un jobject global válido mientras la app esté en ejecución.
        let context = unsafe { JObject::from_raw(ctx.context().cast()) };
        let result = f(&mut env, &context);
        if result.is_err() {
            if let Ok(true) = env.exception_check() {
                if let Ok(exc) = env.exception_occurred() {
                    let _ = env.exception_clear();
                    if let Ok(msg_val) = env.call_method(&exc, "toString", "()Ljava/lang/String;", &[]) {
                        if let Ok(msg_obj) = msg_val.l() {
                            if let Ok(msg) = to_string(&mut env, msg_obj) {
                                return Err(msg);
                            }
                        }
                    }
                }
                let _ = env.exception_clear();
            }
        }
        result
    }

    fn assets_manager<'a>(
        env: &mut jni::JNIEnv<'a>,
        context: &JObject<'_>,
    ) -> JniResult<JObject<'a>> {
        env.call_method(
            context,
            "getAssets",
            "()Landroid/content/res/AssetManager;",
            &[],
        )
        .map_err(|e| e.to_string())?
        .l()
        .map_err(|e| e.to_string())
    }

    fn to_string(env: &mut jni::JNIEnv<'_>, object: JObject<'_>) -> JniResult<String> {
        let s: JString = object.into();
        let java_str = env.get_string(&s).map_err(|e| e.to_string())?;
        Ok(java_str.to_str().map_err(|e| e.to_string())?.to_owned())
    }

    /// `ApplicationInfo.nativeLibraryDir`: único directorio con permiso de ejecución en
    /// Android 10+ (targetSdk >= 29) para los binarios empaquetados como `lib*.so`.
    pub fn native_library_dir() -> Option<PathBuf> {
        let dir = with_context(|env, context| {
            let info = env
                .call_method(
                    context,
                    "getApplicationInfo",
                    "()Landroid/content/pm/ApplicationInfo;",
                    &[],
                )
                .map_err(|e| e.to_string())?
                .l()
                .map_err(|e| e.to_string())?;
            let field = env
                .get_field(&info, "nativeLibraryDir", "Ljava/lang/String;")
                .map_err(|e| e.to_string())?
                .l()
                .map_err(|e| e.to_string())?;
            to_string(env, field)
        })
        .ok()?;
        let path = PathBuf::from(dir);
        if path.is_dir() {
            Some(path)
        } else {
            None
        }
    }

    /// Lee un asset del APK (`assets/<name>`) en memoria.
    pub fn read_asset(name: &str) -> JniResult<Vec<u8>> {
        with_context(|env, context| {
            let assets = assets_manager(env, context)?;
            let jname = env.new_string(name).map_err(|e| e.to_string())?;
            let stream = env
                .call_method(
                    &assets,
                    "open",
                    "(Ljava/lang/String;)Ljava/io/InputStream;",
                    &[(&jname).into()],
                )
                .map_err(|e| e.to_string())?
                .l()
                .map_err(|e| e.to_string())?;
            let chunk: i32 = 256 * 1024;
            let buffer: JByteArray = env.new_byte_array(chunk).map_err(|e| e.to_string())?;
            let mut out: Vec<u8> = Vec::new();
            loop {
                let read = env
                    .call_method(&stream, "read", "([B)I", &[(&buffer).into()])
                    .map_err(|e| e.to_string())?
                    .i()
                    .map_err(|e| e.to_string())?;
                if read <= 0 {
                    break;
                }
                let mut tmp = vec![0i8; read as usize];
                env.get_byte_array_region(&buffer, 0, &mut tmp)
                    .map_err(|e| e.to_string())?;
                out.extend(tmp.iter().map(|&b| b as u8));
            }
            let _ = env.call_method(&stream, "close", "()V", &[]);
            Ok(out)
        })
    }

    /// Lista las entradas de un directorio de assets (`assets/<dir>`).
    pub fn list_assets(dir: &str) -> JniResult<Vec<String>> {
        with_context(|env, context| {
            let assets = assets_manager(env, context)?;
            let jdir = env.new_string(dir).map_err(|e| e.to_string())?;
            let array = env
                .call_method(
                    &assets,
                    "list",
                    "(Ljava/lang/String;)[Ljava/lang/String;",
                    &[(&jdir).into()],
                )
                .map_err(|e| e.to_string())?
                .l()
                .map_err(|e| e.to_string())?;
            let array = JObjectArray::from(array);
            let len = env.get_array_length(&array).map_err(|e| e.to_string())?;
            let mut names = Vec::with_capacity(len as usize);
            for i in 0..len {
                let item = env
                    .get_object_array_element(&array, i)
                    .map_err(|e| e.to_string())?;
                names.push(to_string(env, item)?);
            }
            Ok(names)
        })
    }
}

#[cfg(target_os = "android")]
pub use imp::{list_assets, native_library_dir, read_asset};

#[cfg(not(target_os = "android"))]
pub fn native_library_dir() -> Option<std::path::PathBuf> {
    None
}

#[cfg(not(target_os = "android"))]
pub fn read_asset(_name: &str) -> Result<Vec<u8>, String> {
    Err("Los assets del APK sólo están disponibles en Android".to_string())
}

#[cfg(not(target_os = "android"))]
pub fn list_assets(_dir: &str) -> Result<Vec<String>, String> {
    Ok(Vec::new())
}
