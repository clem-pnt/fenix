//! Médias côté Android, via PhoenixActivity (code Java dans Media.java) : lecture audio
//! (MediaPlayer), enregistrement d'image dans la galerie (MediaStore, Pictures/Discord), partage
//! (ACTION_SEND par MediaProvider) et vidéo dans le lecteur système (ACTION_VIEW). L'état de lecture
//! revient par le rappel `onMediaState`, mis en file puis lu par la boucle native (réveillée par le waker).
//! Aussi : suivi du pincement à deux doigts (`Pinch`).
use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::sys::jint;
use jni::{JNIEnv, JavaVM, NativeMethod};
use phx_ui::app::media::MediaRequest;
use std::sync::{Mutex, OnceLock};

/// État de lecture : (clé, état 0 lecture / 1 pause / 2 fin / 3 erreur, position ms, durée ms).
static QUEUE: Mutex<Vec<(String, i32, i32, i32)>> = Mutex::new(Vec::new());
/// Images de GIF vidéo : la plus récente par source (pas de file qui s'allonge si l'UI est lente).
pub enum GifvMsg { Frame { w: i32, h: i32, rgba: Vec<u8> }, Error, Stopped }
static GIFV: Mutex<Vec<(String, GifvMsg)>> = Mutex::new(Vec::new());
static WAKER: OnceLock<android_activity::AndroidAppWaker> = OnceLock::new();

pub struct Media { vm: JavaVM, activity: GlobalRef }

impl Media {
    pub fn new(app: &android_activity::AndroidApp) -> Option<Media> {
        let _ = WAKER.set(app.create_waker());
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut _) }.ok()?;
        let mut env = vm.attach_current_thread().ok()?;
        let act = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
        let r = (|| -> jni::errors::Result<GlobalRef> {
            let cls = env.get_object_class(&act)?;
            env.register_native_methods(&cls, &[
                NativeMethod { name: "onMediaState".into(), sig: "(Ljava/lang/String;III)V".into(), fn_ptr: on_state as *mut _ },
                NativeMethod { name: "onGifvFrame".into(), sig: "(Ljava/lang/String;[BII)V".into(), fn_ptr: on_gifv as *mut _ },
            ])?;
            env.new_global_ref(&act)
        })();
        if r.is_err() { let _ = env.exception_describe(); let _ = env.exception_clear(); }
        std::mem::forget(act);
        let activity = r.ok()?;
        drop(env);
        Some(Media { vm, activity })
    }

    /// Dossier des médias téléchargés : cache de l'appli (vidé par le système si besoin).
    pub fn dir(app: &android_activity::AndroidApp) -> Option<std::path::PathBuf> {
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut _) }.ok()?;
        let mut env = vm.attach_current_thread().ok()?;
        let act = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
        let r = (|| -> jni::errors::Result<String> {
            let f = env.call_method(&act, "getCacheDir", "()Ljava/io/File;", &[])?.l()?;
            let p = env.call_method(&f, "getAbsolutePath", "()Ljava/lang/String;", &[])?.l()?;
            Ok(env.get_string(&JString::from(p))?.into())
        })();
        if r.is_err() { let _ = env.exception_clear(); }
        std::mem::forget(act);
        r.ok().map(|p| std::path::PathBuf::from(p).join("media"))
    }

    fn call(&self, name: &str, sig: &str, strs: &[&str], ints: &[i32]) {
        let Ok(mut env) = self.vm.attach_current_thread() else { return };
        let r = (|| -> jni::errors::Result<()> {
            let mut objs = vec![];
            for s in strs { objs.push(env.new_string(s)?); }
            let mut args: Vec<JValue> = objs.iter().map(|o| JValue::Object(o)).collect();
            args.extend(ints.iter().map(|i| JValue::Int(*i)));
            env.call_method(self.activity.as_obj(), name, sig, &args)?;
            Ok(())
        })();
        if r.is_err() { let _ = env.exception_describe(); let _ = env.exception_clear(); }
    }

    /// Exécute une demande de l'UI.
    pub fn run(&self, r: MediaRequest) {
        match r {
            MediaRequest::Play { key, path } => self.call("mediaPlay", "(Ljava/lang/String;Ljava/lang/String;)V", &[&key, &path], &[]),
            MediaRequest::Pause => self.call("mediaPause", "()V", &[], &[]),
            MediaRequest::Resume => self.call("mediaResume", "()V", &[], &[]),
            MediaRequest::Seek { ms } => self.call("mediaSeek", "(I)V", &[], &[ms]),
            MediaRequest::Stop => self.call("mediaStop", "()V", &[], &[]),
            MediaRequest::SaveImage { path, name, mime } => self.call("mediaSave", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V", &[&path, &name, &mime], &[]),
            MediaRequest::Share { path, name, mime } => self.call("mediaShare", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V", &[&path, &name, &mime], &[]),
            MediaRequest::OpenVideo { path, mime } => self.call("mediaOpenVideo", "(Ljava/lang/String;Ljava/lang/String;)V", &[&path, &mime], &[]),
            MediaRequest::PlayVideo { url, ua } => self.call("mediaPlayVideo", "(Ljava/lang/String;Ljava/lang/String;)V", &[&url, &ua], &[]),
            MediaRequest::GifvStart { url, path } => self.call("gifvStart", "(Ljava/lang/String;Ljava/lang/String;)V", &[&url, &path], &[]),
            MediaRequest::GifvStop { url } => self.call("gifvStop", "(Ljava/lang/String;)V", &[&url], &[]),
            MediaRequest::Toast(t) => self.call("mediaToast", "(Ljava/lang/String;)V", &[&t], &[]),
        }
    }

    pub fn drain() -> Vec<(String, i32, i32, i32)> { std::mem::take(&mut *QUEUE.lock().unwrap()) }
    pub fn drain_gifv() -> Vec<(String, GifvMsg)> { std::mem::take(&mut *GIFV.lock().unwrap()) }
}

/// Image décodée (RGBA, w > 0), erreur (w == 0) ou arrêt côté Java (w < 0), par source.
extern "system" fn on_gifv(mut env: JNIEnv, _c: JClass, key: JString, data: jni::objects::JByteArray, w: jint, h: jint) {
    let k: String = env.get_string(&key).map(|s| s.into()).unwrap_or_default();
    let msg = if w > 0 && h > 0 {
        match env.convert_byte_array(&data) { Ok(rgba) => GifvMsg::Frame { w, h, rgba }, Err(_) => GifvMsg::Error }
    } else if w < 0 { GifvMsg::Stopped } else { GifvMsg::Error };
    {
        let mut q = GIFV.lock().unwrap();
        match q.iter_mut().find(|(kk, _)| *kk == k) { Some(e) => e.1 = msg, None => q.push((k, msg)) }
    }
    if let Some(w) = WAKER.get() { w.wake(); }
}

extern "system" fn on_state(mut env: JNIEnv, _c: JClass, key: JString, state: jint, pos: jint, dur: jint) {
    let k: String = env.get_string(&key).map(|s| s.into()).unwrap_or_default();
    QUEUE.lock().unwrap().push((k, state, pos, dur));
    if let Some(w) = WAKER.get() { w.wake(); }
}

/// Pincement : écart entre les deux premiers doigts, converti en facteurs successifs.
#[derive(Default)]
pub struct Pinch { span: Option<f32> }

impl Pinch {
    /// Événement tactile à plusieurs doigts (coordonnées en dp). Renvoie l'entrée à transmettre
    /// (None : rien, le geste à un doigt suit son cours habituel).
    pub fn motion(&mut self, pts: &[(f32, f32)], action: android_activity::input::MotionAction) -> Option<phx_ui::app::Input> {
        use android_activity::input::MotionAction as A;
        match action {
            A::Up | A::Cancel | A::Down => { self.span = None; None }
            A::PointerUp => { self.span = None; None }
            A::PointerDown | A::Move if pts.len() >= 2 => {
                let (a, b) = (pts[0], pts[1]);
                let span = (a.0 - b.0).hypot(a.1 - b.1).max(1.0);
                let (cx, cy) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
                let prev = self.span.replace(span);
                Some(phx_ui::app::Input::Pinch { cx, cy, scale: prev.map(|p| span / p).unwrap_or(1.0) })
            }
            _ => None,
        }
    }
    pub fn active(&self) -> bool { self.span.is_some() }
}
