//! Funções que dependem do sistema: área de transferência, compartilhar,
//! permissão de arquivos e pastas onde procurar PDFs.
//! No Android usa JNI; no PC tem versões simples para testes.

use std::path::PathBuf;

#[cfg(target_os = "android")]
mod android {
    use jni::objects::{JObject, JValue};
    use jni::{JNIEnv, JavaVM};

    pub fn com_jni<R>(f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<R>) -> Option<R> {
        let ctx = ndk_context::android_context();
        let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }.ok()?;
        let mut env = vm.attach_current_thread().ok()?;
        let activity = unsafe { JObject::from_raw(ctx.context().cast()) };
        let r = f(&mut env, &activity);
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
        match r {
            Ok(v) => Some(v),
            Err(e) => {
                log::error!("JNI: {e}");
                None
            }
        }
    }

    pub fn sdk() -> i32 {
        com_jni(|env, _| env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?.i()).unwrap_or(0)
    }

    pub fn copiar(texto: &str) -> bool {
        com_jni(|env, act| {
            let nome = env.new_string("clipboard")?;
            let cm = env
                .call_method(act, "getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;", &[JValue::Object(nome.as_ref())])?
                .l()?;
            let rotulo = env.new_string("Conferência")?;
            let t = env.new_string(texto)?;
            let clip = env
                .call_static_method(
                    "android/content/ClipData",
                    "newPlainText",
                    "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;",
                    &[JValue::Object(rotulo.as_ref()), JValue::Object(t.as_ref())],
                )?
                .l()?;
            env.call_method(&cm, "setPrimaryClip", "(Landroid/content/ClipData;)V", &[JValue::Object(clip.as_ref())])?;
            Ok(())
        })
        .is_some()
    }

    pub fn compartilhar(texto: &str) -> bool {
        com_jni(|env, act| {
            let acao = env.new_string("android.intent.action.SEND")?;
            let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::Object(acao.as_ref())])?;
            let tipo = env.new_string("text/plain")?;
            env.call_method(&intent, "setType", "(Ljava/lang/String;)Landroid/content/Intent;", &[JValue::Object(tipo.as_ref())])?;
            let extra = env.new_string("android.intent.extra.TEXT")?;
            let t = env.new_string(texto)?;
            env.call_method(
                &intent,
                "putExtra",
                "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
                &[JValue::Object(extra.as_ref()), JValue::Object(t.as_ref())],
            )?;
            let titulo = env.new_string("Enviar conferência")?;
            let chooser = env
                .call_static_method(
                    "android/content/Intent",
                    "createChooser",
                    "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;",
                    &[JValue::Object(intent.as_ref()), JValue::Object(titulo.as_ref())],
                )?
                .l()?;
            env.call_method(act, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(chooser.as_ref())])?;
            Ok(())
        })
        .is_some()
    }

    pub fn tem_permissao_arquivos() -> bool {
        if sdk() >= 30 {
            com_jni(|env, _| env.call_static_method("android/os/Environment", "isExternalStorageManager", "()Z", &[])?.z())
                .unwrap_or(false)
        } else {
            com_jni(|env, act| {
                let p = env.new_string("android.permission.READ_EXTERNAL_STORAGE")?;
                env.call_method(act, "checkSelfPermission", "(Ljava/lang/String;)I", &[JValue::Object(p.as_ref())])?.i()
            })
            .map(|r| r == 0)
            .unwrap_or(false)
        }
    }

    pub fn pedir_permissao_arquivos() {
        if sdk() >= 30 {
            let ok = com_jni(|env, act| {
                let pacote = env.call_method(act, "getPackageName", "()Ljava/lang/String;", &[])?.l()?;
                let pacote = jni::objects::JString::from(pacote);
                let pacote: String = env.get_string(&pacote)?.into();
                let uri_txt = env.new_string(format!("package:{pacote}"))?;
                let uri = env
                    .call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::Object(uri_txt.as_ref())])?
                    .l()?;
                let acao = env.new_string("android.settings.MANAGE_APP_ALL_FILES_ACCESS_PERMISSION")?;
                let intent = env.new_object(
                    "android/content/Intent",
                    "(Ljava/lang/String;Landroid/net/Uri;)V",
                    &[JValue::Object(acao.as_ref()), JValue::Object(uri.as_ref())],
                )?;
                env.call_method(act, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(intent.as_ref())])?;
                Ok(())
            });
            if ok.is_none() {
                // Alguns aparelhos não têm a tela específica do app: abre a lista geral.
                com_jni(|env, act| {
                    let acao = env.new_string("android.settings.MANAGE_ALL_FILES_ACCESS_PERMISSION")?;
                    let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::Object(acao.as_ref())])?;
                    env.call_method(act, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(intent.as_ref())])?;
                    Ok(())
                });
            }
        } else {
            com_jni(|env, act| {
                let p = env.new_string("android.permission.READ_EXTERNAL_STORAGE")?;
                let arr = env.new_object_array(1, "java/lang/String", &p)?;
                env.call_method(act, "requestPermissions", "([Ljava/lang/String;I)V", &[JValue::Object(arr.as_ref()), JValue::Int(1)])?;
                Ok(())
            });
        }
    }
}

/// Copia o texto. Devolve `true` se conseguiu.
pub fn copiar(ctx: &eframe::egui::Context, texto: &str) -> bool {
    #[cfg(target_os = "android")]
    {
        let _ = ctx;
        android::copiar(texto)
    }
    #[cfg(not(target_os = "android"))]
    {
        ctx.copy_text(texto.to_string());
        true
    }
}

/// Abre o menu "Compartilhar" do Android (WhatsApp, e-mail...).
pub fn compartilhar(texto: &str) -> bool {
    #[cfg(target_os = "android")]
    {
        android::compartilhar(texto)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = texto;
        false
    }
}

pub fn pode_compartilhar() -> bool {
    cfg!(target_os = "android")
}

pub fn tem_permissao_arquivos() -> bool {
    #[cfg(target_os = "android")]
    {
        android::tem_permissao_arquivos()
    }
    #[cfg(not(target_os = "android"))]
    {
        true
    }
}

pub fn pedir_permissao_arquivos() {
    #[cfg(target_os = "android")]
    android::pedir_permissao_arquivos();
}

/// Pasta inicial para navegar.
pub fn pasta_raiz() -> PathBuf {
    if cfg!(target_os = "android") {
        PathBuf::from("/storage/emulated/0")
    } else {
        std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
    }
}

/// Pastas onde os PDFs costumam chegar (downloads, documentos, WhatsApp...).
pub fn pastas_pdf() -> Vec<PathBuf> {
    let r = pasta_raiz();
    let mut v = vec![
        r.join("Download"),
        r.join("Downloads"),
        r.join("Documents"),
        r.join("Documentos"),
        r.join("Android/media/com.whatsapp/WhatsApp/Media/WhatsApp Documents"),
        r.join("Android/media/com.whatsapp.w4b/WhatsApp Business/Media/WhatsApp Business Documents"),
        r.join("WhatsApp/Media/WhatsApp Documents"),
        r.join("Telegram"),
    ];
    if !cfg!(target_os = "android") {
        if let Some(p) = std::env::var_os("LAYOUT_PDF_DIR") {
            v.insert(0, PathBuf::from(p));
        }
        if let Ok(p) = std::env::current_dir() {
            v.push(p);
        }
    }
    v
}
