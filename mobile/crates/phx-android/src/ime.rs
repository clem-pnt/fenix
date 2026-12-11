//! Lien avec le clavier Android via PhoenixActivity (InputConnection). Les rappels Java arrivent sur
//! le thread UI : ils sont mis en file puis appliqués par la boucle native, réveillée par le waker.
use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::sys::jint;
use jni::{JNIEnv, JavaVM, NativeMethod};
use std::sync::{Mutex, OnceLock};

pub enum ImeEvent { State(String), Action }

static QUEUE: Mutex<Vec<ImeEvent>> = Mutex::new(Vec::new());
static WAKER: OnceLock<android_activity::AndroidAppWaker> = OnceLock::new();

pub struct Ime { vm: JavaVM, activity: GlobalRef }

impl Ime {
    pub fn new(app: &android_activity::AndroidApp) -> Option<Ime> {
        let _ = WAKER.set(app.create_waker());
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut _) }.ok()?;
        let mut env = vm.attach_current_thread().ok()?;
        let act = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
        let r = (|| -> jni::errors::Result<GlobalRef> {
            let cls = env.get_object_class(&act)?;
            env.register_native_methods(&cls, &[
                NativeMethod { name: "onImeState".into(), sig: "(Ljava/lang/String;III)V".into(), fn_ptr: on_state as *mut _ },
                NativeMethod { name: "onImeAction".into(), sig: "()V".into(), fn_ptr: on_action as *mut _ },
            ])?;
            env.new_global_ref(&act)
        })();
        if r.is_err() { let _ = env.exception_describe(); let _ = env.exception_clear(); }
        std::mem::forget(act);
        let activity = r.ok()?;
        drop(env);
        Some(Ime { vm, activity })
    }
    fn call(&self, f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<()>) {
        let Ok(mut env) = self.vm.attach_current_thread() else { return };
        if f(&mut env, self.activity.as_obj()).is_err() { let _ = env.exception_describe(); let _ = env.exception_clear(); }
    }
    pub fn show(&self, kind: i32, text: &str) {
        self.call(|env, a| { let s = env.new_string(text)?; env.call_method(a, "showIme", "(ILjava/lang/String;)V", &[JValue::Int(kind), (&s).into()])?; Ok(()) });
    }
    pub fn set_text(&self, text: &str) {
        self.call(|env, a| { let s = env.new_string(text)?; env.call_method(a, "setImeText", "(Ljava/lang/String;)V", &[(&s).into()])?; Ok(()) });
    }
    pub fn copy(&self, text: &str) {
        self.call(|env, a| { let s = env.new_string(text)?; env.call_method(a, "copy", "(Ljava/lang/String;)V", &[(&s).into()])?; Ok(()) });
    }
    /// Ouvre une URL dans le navigateur (Intent ACTION_VIEW, PhoenixActivity.openUrl).
    pub fn open_url(&self, url: &str) {
        self.call(|env, a| { let s = env.new_string(url)?; env.call_method(a, "openUrl", "(Ljava/lang/String;)V", &[(&s).into()])?; Ok(()) });
    }
    /// Feuille de partage système pour un texte (Intent ACTION_SEND text/plain, PhoenixActivity.shareText).
    pub fn share_text(&self, text: &str) {
        self.call(|env, a| { let s = env.new_string(text)?; env.call_method(a, "shareText", "(Ljava/lang/String;)V", &[(&s).into()])?; Ok(()) });
    }
    pub fn hide(&self) { self.call(|env, a| { env.call_method(a, "hideIme", "()V", &[])?; Ok(()) }); }
    pub fn drain() -> Vec<ImeEvent> { std::mem::take(&mut *QUEUE.lock().unwrap()) }
}

fn push(e: ImeEvent) {
    QUEUE.lock().unwrap().push(e);
    if let Some(w) = WAKER.get() { w.wake(); }
}

extern "system" fn on_state(mut env: JNIEnv, _c: JClass, text: JString, _cur: jint, _cs: jint, _ce: jint) {
    let t: String = env.get_string(&text).map(|s| s.into()).unwrap_or_default();
    push(ImeEvent::State(t));
}
extern "system" fn on_action(_env: JNIEnv, _c: JClass) { push(ImeEvent::Action); }
