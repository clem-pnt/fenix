//! Sélecteur de fichiers système via PhoenixActivity : `pickFiles(kind)` ouvre le sélecteur, le
//! résultat revient par le rappel natif `onFilesPicked` (fichiers copiés dans le cache de l'appli),
//! mis en file puis lu par la boucle native (réveillée par le waker), comme le clavier.
use jni::objects::{GlobalRef, JClass, JObject, JObjectArray, JString, JValue};
use jni::{JNIEnv, JavaVM, NativeMethod};
use phx_ui::app::attach::{PickKind, Picked};
use std::sync::{Mutex, OnceLock};

/// Fichier rendu par le sélecteur : (chemin dans le cache ou « trop-gros:taille », nom, MIME).
static QUEUE: Mutex<Vec<Vec<(String, String, String)>>> = Mutex::new(Vec::new());
static WAKER: OnceLock<android_activity::AndroidAppWaker> = OnceLock::new();

pub struct Picker { vm: JavaVM, activity: GlobalRef }

/// Résultat d'une sélection, prêt pour l'UI.
pub struct Selection { pub files: Vec<Picked>, pub too_large: Vec<(String, u64)> }

impl Picker {
    pub fn new(app: &android_activity::AndroidApp) -> Option<Picker> {
        let _ = WAKER.set(app.create_waker());
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut _) }.ok()?;
        let mut env = vm.attach_current_thread().ok()?;
        let act = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
        let r = (|| -> jni::errors::Result<GlobalRef> {
            let cls = env.get_object_class(&act)?;
            env.register_native_methods(&cls, &[
                NativeMethod { name: "onFilesPicked".into(), sig: "([Ljava/lang/String;[Ljava/lang/String;[Ljava/lang/String;)V".into(), fn_ptr: on_picked as *mut _ },
            ])?;
            env.new_global_ref(&act)
        })();
        if r.is_err() { let _ = env.exception_describe(); let _ = env.exception_clear(); }
        std::mem::forget(act);
        let activity = r.ok()?;
        drop(env);
        Some(Picker { vm, activity })
    }

    /// Ouvre le sélecteur système (0 : photos et vidéos, 1 : fichiers).
    pub fn open(&self, kind: PickKind) {
        let Ok(mut env) = self.vm.attach_current_thread() else { return };
        let k = match kind { PickKind::Media => 0, PickKind::Files => 1, PickKind::Image => 2 };
        if env.call_method(self.activity.as_obj(), "pickFiles", "(I)V", &[JValue::Int(k)]).is_err() {
            let _ = env.exception_describe(); let _ = env.exception_clear();
        }
    }

    /// Sélections terminées : lit puis efface les copies du cache.
    pub fn drain() -> Vec<Selection> {
        let batches = std::mem::take(&mut *QUEUE.lock().unwrap());
        batches.into_iter().map(|b| {
            let mut s = Selection { files: vec![], too_large: vec![] };
            for (path, name, mime) in b {
                if let Some(n) = path.strip_prefix("trop-gros:") { s.too_large.push((name, n.parse().unwrap_or(0))); continue; }
                match std::fs::read(&path) {
                    Ok(bytes) => s.files.push(Picked { name, mime, bytes }),
                    Err(e) => log::error!("fichier choisi illisible ({name}) : {e}"),
                }
                let _ = std::fs::remove_file(&path);
            }
            s
        }).collect()
    }
}

fn strings(env: &mut JNIEnv, a: &JObjectArray) -> Vec<String> {
    let n = env.get_array_length(a).unwrap_or(0);
    (0..n).map(|i| env.get_object_array_element(a, i).ok()
        .and_then(|o| env.get_string(&JString::from(o)).ok().map(|s| s.into())).unwrap_or_default()).collect()
}

extern "system" fn on_picked(mut env: JNIEnv, _c: JClass, paths: JObjectArray, names: JObjectArray, mimes: JObjectArray) {
    let (p, n, m) = (strings(&mut env, &paths), strings(&mut env, &names), strings(&mut env, &mimes));
    let batch = p.into_iter().zip(n).zip(m).map(|((p, n), m)| (p, n, m)).collect();
    QUEUE.lock().unwrap().push(batch);
    if let Some(w) = WAKER.get() { w.wake(); }
}
