//! Galerie du panneau « + » via PhoenixActivity / Galerie.java : permission, pages MediaStore et miniatures.
//! Les rappels natifs mettent les réponses en file ; la boucle native les lit (réveillée par le waker).
use jni::objects::{GlobalRef, JByteArray, JClass, JIntArray, JLongArray, JObject, JObjectArray, JString, JValue};
use jni::{JNIEnv, JavaVM, NativeMethod};
use phx_ui::app::galerie::{GalItem, GalReq};
use std::sync::{Mutex, OnceLock};

pub enum Msg { Etat(i32), Items { offset: usize, items: Vec<GalItem>, fin: bool }, Thumb { id: i64, bytes: Vec<u8> } }

static QUEUE: Mutex<Vec<Msg>> = Mutex::new(Vec::new());
static WAKER: OnceLock<android_activity::AndroidAppWaker> = OnceLock::new();

pub struct Galerie { vm: JavaVM, activity: GlobalRef }

impl Galerie {
    pub fn new(app: &android_activity::AndroidApp) -> Option<Galerie> {
        let _ = WAKER.set(app.create_waker());
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut _) }.ok()?;
        let mut env = vm.attach_current_thread().ok()?;
        let act = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
        let r = (|| -> jni::errors::Result<GlobalRef> {
            let cls = env.get_object_class(&act)?;
            env.register_native_methods(&cls, &[
                NativeMethod { name: "onGalerieEtat".into(), sig: "(I)V".into(), fn_ptr: on_etat as *mut _ },
                NativeMethod { name: "onGalerieItems".into(), sig: "(I[J[Ljava/lang/String;[I[JZ)V".into(), fn_ptr: on_items as *mut _ },
                NativeMethod { name: "onGalerieMiniature".into(), sig: "(J[B)V".into(), fn_ptr: on_thumb as *mut _ },
            ])?;
            env.new_global_ref(&act)
        })();
        if r.is_err() { let _ = env.exception_describe(); let _ = env.exception_clear(); }
        std::mem::forget(act);
        let activity = r.ok()?;
        drop(env);
        Some(Galerie { vm, activity })
    }

    /// Exécute une demande de l'interface.
    pub fn run(&self, req: GalReq) {
        let Ok(mut env) = self.vm.attach_current_thread() else { return };
        let r = env.with_local_frame(16, |env| -> jni::errors::Result<()> {
            let a = self.activity.as_obj();
            match &req {
                GalReq::Ouvrir => { env.call_method(a, "galerieOuvrir", "()V", &[])?; }
                GalReq::Demander => { env.call_method(a, "galerieDemander", "()V", &[])?; }
                GalReq::Parametres => { env.call_method(a, "galerieParametres", "()V", &[])?; }
                GalReq::Photo => { env.call_method(a, "galeriePhoto", "()V", &[])?; }
                GalReq::Charger { offset, n } => { env.call_method(a, "galerieCharger", "(II)V", &[JValue::Int(*offset as i32), JValue::Int(*n as i32)])?; }
                GalReq::Miniature { id, uri, video } => {
                    let u = env.new_string(uri)?;
                    env.call_method(a, "galerieMiniature", "(JLjava/lang/String;Z)V", &[JValue::Long(*id), JValue::Object(&u), JValue::Bool(*video as u8)])?;
                }
                GalReq::Joindre(uris) => {
                    let tab = env.new_object_array(uris.len() as i32, "java/lang/String", JObject::null())?;
                    for (i, u) in uris.iter().enumerate() { let s = env.new_string(u)?; env.set_object_array_element(&tab, i as i32, s)?; }
                    env.call_method(a, "galerieJoindre", "([Ljava/lang/String;)V", &[JValue::Object(&tab)])?;
                }
            }
            Ok(())
        });
        if r.is_err() { let _ = env.exception_describe(); let _ = env.exception_clear(); }
    }

    pub fn drain() -> Vec<Msg> { std::mem::take(&mut *QUEUE.lock().unwrap()) }
}

fn push(m: Msg) {
    QUEUE.lock().unwrap().push(m);
    if let Some(w) = WAKER.get() { w.wake(); }
}

extern "system" fn on_etat(_env: JNIEnv, _c: JClass, etat: i32) { push(Msg::Etat(etat)); }

extern "system" fn on_items(mut env: JNIEnv, _c: JClass, offset: i32, ids: JLongArray, uris: JObjectArray, types: JIntArray, durs: JLongArray, fin: u8) {
    let n = env.get_array_length(&ids).unwrap_or(0) as usize;
    let (mut i, mut t, mut d) = (vec![0i64; n], vec![0i32; n], vec![0i64; n]);
    let _ = env.get_long_array_region(&ids, 0, &mut i);
    let _ = env.get_int_array_region(&types, 0, &mut t);
    let _ = env.get_long_array_region(&durs, 0, &mut d);
    let items = (0..n).map(|k| {
        let uri: String = env.get_object_array_element(&uris, k as i32).ok().map(|o| {
            let js = JString::from(o);
            let s = env.get_string(&js).map(|s| s.into()).unwrap_or_default();
            let _ = env.delete_local_ref(js);
            s
        }).unwrap_or_default();
        GalItem { id: i[k], uri, video: t[k] == 1, dur_ms: d[k] }
    }).collect();
    push(Msg::Items { offset: offset.max(0) as usize, items, fin: fin != 0 });
}

extern "system" fn on_thumb(env: JNIEnv, _c: JClass, id: i64, jpeg: JByteArray) {
    let bytes = env.convert_byte_array(&jpeg).unwrap_or_default();
    push(Msg::Thumb { id, bytes });
}
