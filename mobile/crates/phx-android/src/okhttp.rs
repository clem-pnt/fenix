//! Transport OkHttp (classe Java `fr.aragonite.phoenix.Net`) : la même pile HTTP/TLS que l'appli
//! officielle. Les appels partent du thread réseau (JNI attaché en permanence) ; les réponses arrivent
//! sur les threads d'OkHttp et sont routées par identifiant vers les futures en attente.
use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JObjectArray, JString, JValue};
use jni::sys::{jint, jlong};
use jni::{JNIEnv, JavaVM, NativeMethod};
use phx_core::net::{BoxFut, HttpReq, HttpResp, Transport, WsIn, WsOut, WsPair};
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::{mpsc, oneshot};

static PENDING: OnceLock<Mutex<HashMap<i64, oneshot::Sender<Result<HttpResp, String>>>>> = OnceLock::new();
static SOCKETS: OnceLock<Mutex<HashMap<i64, mpsc::UnboundedSender<WsIn>>>> = OnceLock::new();
static NEXT: AtomicI64 = AtomicI64::new(1);
fn pending() -> &'static Mutex<HashMap<i64, oneshot::Sender<Result<HttpResp, String>>>> { PENDING.get_or_init(Default::default) }
fn sockets() -> &'static Mutex<HashMap<i64, mpsc::UnboundedSender<WsIn>>> { SOCKETS.get_or_init(Default::default) }

pub struct OkHttp { vm: Arc<JavaVM>, class: GlobalRef }

// Ferme aussi une ouverture en cours si la session est arrêtée avant onOpen.
struct FermetureSocket { id: i64, vm: Arc<JavaVM>, classe: GlobalRef }

impl Drop for FermetureSocket {
    fn drop(&mut self) {
        let _ = OkHttp::call(&self.vm, &self.classe, |env, cls| {
            env.call_static_method(cls, "wsClose", "(J)V", &[JValue::Long(self.id)])?;
            Ok(())
        });
        sockets().lock().unwrap().remove(&self.id);
    }
}

fn strings(env: &mut JNIEnv, kv: &[(String, String)]) -> jni::errors::Result<JObjectArray<'static>> {
    let arr = env.new_object_array((kv.len() * 2) as i32, "java/lang/String", JObject::null())?;
    for (i, (k, v)) in kv.iter().enumerate() {
        let (k, v) = (env.new_string(k)?, env.new_string(v)?);
        env.set_object_array_element(&arr, (2 * i) as i32, k)?;
        env.set_object_array_element(&arr, (2 * i + 1) as i32, v)?;
    }
    // la référence locale vit le temps de l'appel JNI en cours
    Ok(unsafe { JObjectArray::from_raw(arr.into_raw()) })
}

impl OkHttp {
    /// Charge `Net` via le chargeur de classes de l'appli et enregistre les rappels natifs.
    pub fn new(vm_ptr: *mut std::ffi::c_void, activity: *mut std::ffi::c_void) -> Option<Self> {
        let vm = unsafe { JavaVM::from_raw(vm_ptr as *mut _) }.ok()?;
        let mut env = vm.attach_current_thread().ok()?;
        let act = unsafe { JObject::from_raw(activity as jni::sys::jobject) };
        let r = (|| -> jni::errors::Result<GlobalRef> {
            let loader = env.call_method(&act, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
            let name = env.new_string("fr.aragonite.phoenix.Net")?;
            let cls = env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[(&name).into()])?.l()?;
            let cls = JClass::from(cls);
            env.register_native_methods(&cls, &[
                NativeMethod { name: "onResponse".into(), sig: "(JI[Ljava/lang/String;[BLjava/lang/String;)V".into(), fn_ptr: on_response as *mut _ },
                NativeMethod { name: "onWs".into(), sig: "(JILjava/lang/String;[BI)V".into(), fn_ptr: on_ws as *mut _ },
            ])?;
            env.new_global_ref(cls)
        })();
        if r.is_err() { let _ = env.exception_describe(); let _ = env.exception_clear(); }
        std::mem::forget(act);
        let class = r.ok()?;
        drop(env);
        Some(OkHttp { vm: Arc::new(vm), class })
    }

    fn call<F: FnOnce(&mut JNIEnv, &JClass) -> jni::errors::Result<()>>(vm: &JavaVM, class: &GlobalRef, f: F) -> Result<(), String> {
        let mut env = vm.attach_current_thread_permanently().map_err(|e| e.to_string())?;
        let cls: &JClass = class.as_obj().into();
        let r = env.with_local_frame(16, |env| f(env, cls));
        if r.is_err() { let _ = env.exception_clear(); }
        r.map_err(|e| e.to_string())
    }
}

impl Transport for OkHttp {
    fn http(&self, r: HttpReq) -> BoxFut<Result<HttpResp, String>> {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        pending().lock().unwrap().insert(id, tx);
        let res = OkHttp::call(&self.vm, &self.class, |env, cls| {
            let (m, u) = (env.new_string(r.method)?, env.new_string(&r.url)?);
            let h = strings(env, &r.headers)?;
            let body: JObject = match &r.body { Some(b) => env.byte_array_from_slice(b)?.into(), None => JObject::null() };
            env.call_static_method(cls, "request", "(JLjava/lang/String;Ljava/lang/String;[Ljava/lang/String;[B)V",
                &[JValue::Long(id), (&m).into(), (&u).into(), (&h).into(), (&body).into()])?;
            Ok(())
        });
        if let Err(e) = res { pending().lock().unwrap().remove(&id); return Box::pin(async move { Err(e) }); }
        Box::pin(async move { rx.await.unwrap_or_else(|_| Err("requête abandonnée".into())) })
    }

    fn ws(&self, url: String, headers: Vec<(String, String)>) -> BoxFut<Result<WsPair, String>> {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let (in_tx, mut in_rx) = mpsc::unbounded_channel();
        sockets().lock().unwrap().insert(id, in_tx);
        let (vm, class) = (self.vm.clone(), self.class.clone());
        let res = OkHttp::call(&vm, &class, |env, cls| {
            let u = env.new_string(&url)?;
            let h = strings(env, &headers)?;
            env.call_static_method(cls, "wsOpen", "(JLjava/lang/String;[Ljava/lang/String;)V", &[JValue::Long(id), (&u).into(), (&h).into()])?;
            Ok(())
        });
        let fermeture = FermetureSocket { id, vm: vm.clone(), classe: class.clone() };
        Box::pin(async move {
            res?;
            // attend l'ouverture (premier événement : 0 ouvert, sinon échec)
            match in_rx.recv().await {
                Some(WsIn::Text(s)) if s == "\u{0}open" => {}
                Some(WsIn::Closed(c, r)) => { sockets().lock().unwrap().remove(&id); return Err(format!("{c} {r}")); }
                _ => { sockets().lock().unwrap().remove(&id); return Err("ouverture impossible".into()); }
            }
            let (out_tx, mut out_rx) = mpsc::unbounded_channel::<WsOut>();
            std::thread::Builder::new().name("phx-ws-out".into()).spawn(move || {
                while let Some(o) = out_rx.blocking_recv() {
                    let close = matches!(o, WsOut::Close);
                    let _ = OkHttp::call(&vm, &class, |env, cls| {
                        match &o {
                            WsOut::Text(t) => { let s = env.new_string(t)?; env.call_static_method(cls, "wsSend", "(JLjava/lang/String;)Z", &[JValue::Long(id), (&s).into()])?; }
                            WsOut::Close => { env.call_static_method(cls, "wsClose", "(J)V", &[JValue::Long(id)])?; }
                        }
                        Ok(())
                    });
                    if close { break; }
                }
                drop(fermeture);
            }).map_err(|e| e.to_string())?;
            Ok((out_tx, in_rx))
        })
    }
}

extern "system" fn on_response(mut env: JNIEnv, _c: JClass, id: jlong, status: jint, headers: JObjectArray, body: JByteArray, err: JString) {
    let Some(tx) = pending().lock().unwrap().remove(&id) else { return };
    let r = (|| -> Result<HttpResp, String> {
        if status == 0 {
            let e: String = if err.is_null() { "réseau".into() } else { env.get_string(&err).map(|s| s.into()).unwrap_or_default() };
            return Err(e);
        }
        let n = env.get_array_length(&headers).map_err(|e| e.to_string())?;
        let mut hs = Vec::with_capacity(n as usize / 2);
        let mut i = 0;
        while i + 1 < n {
            let k: String = env.get_object_array_element(&headers, i).map(JString::from).and_then(|s| env.get_string(&s).map(|x| x.into())).unwrap_or_default();
            let v: String = env.get_object_array_element(&headers, i + 1).map(JString::from).and_then(|s| env.get_string(&s).map(|x| x.into())).unwrap_or_default();
            hs.push((k, v)); i += 2;
        }
        let b = if body.is_null() { vec![] } else { env.convert_byte_array(&body).map_err(|e| e.to_string())? };
        Ok(HttpResp { status: status as u16, headers: hs, body: b })
    })();
    let _ = tx.send(r);
}

extern "system" fn on_ws(mut env: JNIEnv, _c: JClass, id: jlong, kind: jint, text: JString, bin: JByteArray, code: jint) {
    let Some(tx) = sockets().lock().unwrap().get(&id).cloned() else { return };
    let s = |env: &mut JNIEnv| -> String { if text.is_null() { String::new() } else { env.get_string(&text).map(|x| x.into()).unwrap_or_default() } };
    let e = match kind {
        0 => WsIn::Text("\u{0}open".into()),
        1 => WsIn::Text(s(&mut env)),
        2 => WsIn::Binary(if bin.is_null() { vec![] } else { env.convert_byte_array(&bin).unwrap_or_default() }),
        _ => WsIn::Closed(code as u16, s(&mut env)),
    };
    let _ = tx.send(e);
}
