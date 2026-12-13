//! Notifications push (UnifiedPush) : relais vers PhoenixActivity / Push.java. L'inscription, les clés,
//! le déchiffrement et l'affichage sont côté Java (ils doivent marcher appli fermée) ; ici on transmet
//! le compte connecté et on lit l'état pour la page « Notifications ».
use jni::objects::{JObject, JString};
use phx_ui::app::notifpush::PushRequest;

fn appel<T>(app: &android_activity::AndroidApp, f: impl FnOnce(&mut jni::JNIEnv, &JObject) -> jni::errors::Result<T>) -> Option<T> {
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr() as *mut _) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let act = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
    let r = env.with_local_frame(8, |env| f(env, &act));
    std::mem::forget(act);
    if r.is_err() { let _ = env.exception_describe(); let _ = env.exception_clear(); }
    r.ok()
}

/// Exécute une demande de l'interface ; renvoie l'état JSON pour `PushRequest::Etat`.
pub fn run(app: &android_activity::AndroidApp, r: PushRequest) -> Option<String> {
    match r {
        PushRequest::Activer { instance, jeton } => appel(app, |env, act| {
            let i = env.new_string(&instance)?;
            let j = env.new_string(&jeton)?;
            env.call_method(act, "pushActiver", "(Ljava/lang/String;Ljava/lang/String;)V", &[(&i).into(), (&j).into()])?;
            Ok(None)
        })?,
        PushRequest::Desactiver => appel(app, |env, act| { env.call_method(act, "pushDesactiver", "()V", &[])?; Ok(None) })?,
        PushRequest::Permission => appel(app, |env, act| { env.call_method(act, "pushPermission", "()V", &[])?; Ok(None) })?,
        PushRequest::Etat => appel(app, |env, act| {
            let o = env.call_method(act, "pushEtat", "()Ljava/lang/String;", &[])?.l()?;
            let s: String = env.get_string(&JString::from(o))?.into();
            Ok(Some(s))
        })?,
    }
}
