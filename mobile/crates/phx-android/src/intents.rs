//! Intents entrants de PhoenixActivity : liens de l'instance ouverts depuis une autre appli (VIEW) et partage
//! vers l'appli (SEND / SEND_MULTIPLE). Les rappels natifs `onLink` et `onShared` mettent les demandes en
//! file ; la boucle native les lit (réveillée par le waker), comme le sélecteur de fichiers.
//! Les rappels ne sont enregistrés qu'ici : la plateforme Java attend `nativeReady()` avant d'en émettre.
use jni::objects::{GlobalRef, JClass, JObject, JObjectArray, JString};
use jni::{JNIEnv, NativeMethod};
use phx_ui::app::attach::Picked;
use std::sync::Mutex;

pub enum Incoming { Maj(i32, String), Link(String), Share { text: String, files: Vec<Picked> } }

static QUEUE: Mutex<Vec<Incoming>> = Mutex::new(Vec::new());
static WAKER: Mutex<Option<android_activity::AndroidAppWaker>> = Mutex::new(None);

/// Enregistre les rappels puis prévient Java qu'il peut livrer l'intent de lancement.
pub fn init(app: &android_activity::AndroidApp) {
    *WAKER.lock().unwrap() = Some(app.create_waker());
    let Ok(vm) = (unsafe { jni::JavaVM::from_raw(app.vm_as_ptr() as *mut _) }) else { return };
    let Ok(mut env) = vm.attach_current_thread() else { return };
    let act = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
    let r = (|| -> jni::errors::Result<GlobalRef> {
        let cls = env.get_object_class(&act)?;
        env.register_native_methods(&cls, &[
            NativeMethod { name: "onMaj".into(), sig: "(ILjava/lang/String;)V".into(), fn_ptr: on_maj as *mut _ },
            NativeMethod { name: "onLink".into(), sig: "(Ljava/lang/String;)V".into(), fn_ptr: on_link as *mut _ },
            NativeMethod { name: "onShared".into(), sig: "(Ljava/lang/String;[Ljava/lang/String;[Ljava/lang/String;[Ljava/lang/String;)V".into(), fn_ptr: on_shared as *mut _ },
        ])?;
        let g = env.new_global_ref(&act)?;
        env.call_method(&act, "nativeReady", "()V", &[])?;
        Ok(g)
    })();
    if r.is_err() { let _ = env.exception_describe(); let _ = env.exception_clear(); }
    std::mem::forget(act);
}

/// Demandes reçues depuis le dernier appel (fichiers partagés lus puis effacés du cache).
pub fn drain() -> Vec<Incoming> { std::mem::take(&mut *QUEUE.lock().unwrap()) }

fn push(i: Incoming) {
    QUEUE.lock().unwrap().push(i);
    if let Some(w) = WAKER.lock().unwrap().as_ref() { w.wake(); }
}

fn strings(env: &mut JNIEnv, a: &JObjectArray) -> Vec<String> {
    let n = env.get_array_length(a).unwrap_or(0);
    (0..n).map(|i| env.get_object_array_element(a, i).ok()
        .and_then(|o| env.get_string(&JString::from(o)).ok().map(|s| s.into())).unwrap_or_default()).collect()
}

extern "system" fn on_link(mut env: JNIEnv, _c: JClass, url: JString) {
    let u: String = env.get_string(&url).map(|s| s.into()).unwrap_or_default();
    if !u.is_empty() { push(Incoming::Link(u)); }
}

extern "system" fn on_shared(mut env: JNIEnv, _c: JClass, text: JString, paths: JObjectArray, names: JObjectArray, mimes: JObjectArray) {
    let text: String = env.get_string(&text).map(|s| s.into()).unwrap_or_default();
    let (p, n, m) = (strings(&mut env, &paths), strings(&mut env, &names), strings(&mut env, &mimes));
    let mut files = vec![];
    for ((path, name), mime) in p.into_iter().zip(n).zip(m) {
        // fichier trop gros : non copié par Java, ignoré ici
        if path.starts_with("trop-gros:") { continue; }
        match std::fs::read(&path) {
            Ok(bytes) => files.push(Picked { name, mime, bytes }),
            Err(e) => log::error!("fichier partagé illisible ({name}) : {e}"),
        }
        let _ = std::fs::remove_file(&path);
    }
    if !text.is_empty() || !files.is_empty() { push(Incoming::Share { text, files }); }
}

extern "system" fn on_maj(mut env: JNIEnv, _c: JClass, type_: i32, texte: JString) {
    let texte = env.get_string(&texte).map(|s| s.into()).unwrap_or_default();
    push(Incoming::Maj(type_, texte));
}

pub fn mise_a_jour(app: &android_activity::AndroidApp, url: &str, empreinte: &str) -> jni::errors::Result<()> {
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr() as *mut _)? };
    let mut env = vm.attach_current_thread()?;
    env.with_local_frame(4, |env| {
        let act = unsafe { JObject::from_raw(app.activity_as_ptr() as _) };
        let url = env.new_string(url)?;
        let empreinte = env.new_string(empreinte)?;
        let resultat = env.call_method(act, "miseAJour", "(Ljava/lang/String;Ljava/lang/String;)V", &[(&url).into(), (&empreinte).into()]);
        if resultat.is_err() { env.exception_clear()?; }
        resultat.map(|_| ())
    })
}
