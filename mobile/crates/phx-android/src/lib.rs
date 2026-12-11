//! Point d'entrée Android (NativeActivity) : EGL + Skia GL, boucle d'événements, clavier.
#![cfg(target_os = "android")]
use android_activity::{
    input::{InputEvent, KeyAction, KeyMapChar, Keycode, MotionAction},
    AndroidApp, InputStatus, MainEvent, PollEvent,
};
use khronos_egl as egl;
use phx_ui::app::{App, Input};
use skia_safe::{gpu, ColorType};
use std::time::{Duration, Instant};
mod ime;
mod picker;
mod galerie;
mod intents;
mod media;

struct Gfx {
    egl: egl::Instance<egl::Static>,
    display: egl::Display,
    surface: egl::Surface,
    context: egl::Context,
    gr: gpu::DirectContext,
    sk: skia_safe::Surface,
    w: i32,
    h: i32,
}

const GL_RGBA8: u32 = 0x8058;

fn make_skia_surface(gr: &mut gpu::DirectContext, w: i32, h: i32) -> skia_safe::Surface {
    let fb = gpu::gl::FramebufferInfo { fboid: 0, format: GL_RGBA8, ..Default::default() };
    let brt = gpu::backend_render_targets::make_gl((w, h), 0, 8, fb);
    gpu::surfaces::wrap_backend_render_target(gr, &brt, gpu::SurfaceOrigin::BottomLeft, ColorType::RGBA8888, None, None)
        .expect("surface Skia")
}

impl Gfx {
    fn new(window: &ndk::native_window::NativeWindow) -> Gfx {
        let egl = egl::Instance::new(egl::Static);
        let display = unsafe { egl.get_display(egl::DEFAULT_DISPLAY) }.expect("display EGL");
        egl.initialize(display).expect("init EGL");
        let attrs = [egl::RED_SIZE, 8, egl::GREEN_SIZE, 8, egl::BLUE_SIZE, 8, egl::ALPHA_SIZE, 8, egl::STENCIL_SIZE, 8,
            egl::RENDERABLE_TYPE, egl::OPENGL_ES3_BIT, egl::SURFACE_TYPE, egl::WINDOW_BIT, egl::NONE];
        let config = egl.choose_first_config(display, &attrs).unwrap().expect("config EGL");
        let ctx_attrs = [egl::CONTEXT_MAJOR_VERSION, 3, egl::NONE];
        egl.bind_api(egl::OPENGL_ES_API).unwrap();
        let context = egl.create_context(display, config, None, &ctx_attrs).expect("contexte EGL");
        let surface = unsafe { egl.create_window_surface(display, config, window.ptr().as_ptr() as egl::NativeWindowType, None) }.expect("surface EGL");
        egl.make_current(display, Some(surface), Some(surface), Some(context)).unwrap();
        let _ = egl.swap_interval(display, 1);
        let interface = gpu::gl::Interface::new_native().expect("interface GL");
        let mut gr = gpu::direct_contexts::make_gl(interface, None).expect("contexte Skia");
        let (w, h) = (window.width(), window.height());
        let sk = make_skia_surface(&mut gr, w, h);
        Gfx { egl, display, surface, context, gr, sk, w, h }
    }
    fn resize(&mut self, w: i32, h: i32) {
        if w != self.w || h != self.h { self.w = w; self.h = h; self.sk = make_skia_surface(&mut self.gr, w, h); }
    }
    fn destroy(self) {
        let _ = self.egl.make_current(self.display, None, None, None);
        let _ = self.egl.destroy_surface(self.display, self.surface);
        let _ = self.egl.destroy_context(self.display, self.context);
    }
}

/// Insets système en pixels (haut, bas barres système, bas clavier), via JNI.
fn insets(app: &AndroidApp) -> Option<(i32, i32, i32)> {
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr() as *mut _) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let act = unsafe { jni::objects::JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
    let r = (|| -> jni::errors::Result<(i32, i32, i32)> {
        let win = env.call_method(&act, "getWindow", "()Landroid/view/Window;", &[])?.l()?;
        let decor = env.call_method(&win, "getDecorView", "()Landroid/view/View;", &[])?.l()?;
        let ins = env.call_method(&decor, "getRootWindowInsets", "()Landroid/view/WindowInsets;", &[])?.l()?;
        if ins.is_null() { return Ok((0, 0, 0)); }
        let get = |env: &mut jni::JNIEnv, ty: i32| -> jni::errors::Result<(i32, i32)> {
            let i = env.call_method(&ins, "getInsets", "(I)Landroid/graphics/Insets;", &[ty.into()])?.l()?;
            let top = env.get_field(&i, "top", "I")?.i()?;
            let bottom = env.get_field(&i, "bottom", "I")?.i()?;
            Ok((top, bottom))
        };
        let (st, sb) = get(&mut env, 7)?; // statusBars | navigationBars | captionBar
        let (_, ib) = get(&mut env, 8)?;  // ime
        Ok((st, sb, ib))
    })();
    if r.is_err() { let _ = env.exception_clear(); }
    std::mem::forget(act);
    r.ok()
}

/// Échelle de police système (Configuration.fontScale), via JNI.
fn font_scale(app: &AndroidApp) -> Option<f32> {
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr() as *mut _) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let act = unsafe { jni::objects::JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
    let r = (|| -> jni::errors::Result<f32> {
        let res = env.call_method(&act, "getResources", "()Landroid/content/res/Resources;", &[])?.l()?;
        let conf = env.call_method(&res, "getConfiguration", "()Landroid/content/res/Configuration;", &[])?.l()?;
        env.get_field(&conf, "fontScale", "F")?.f()
    })();
    if r.is_err() { let _ = env.exception_clear(); }
    std::mem::forget(act);
    r.ok()
}

/// Lance CaptchaActivity (WebView hCaptcha) ; la réponse sera écrite dans `out`.
fn start_captcha(app: &AndroidApp, sitekey: &str, rqdata: Option<&str>, out: &str) -> bool {
    let Ok(vm) = (unsafe { jni::JavaVM::from_raw(app.vm_as_ptr() as *mut _) }) else { return false };
    let Ok(mut env) = vm.attach_current_thread() else { return false };
    let act = unsafe { jni::objects::JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
    let r = (|| -> jni::errors::Result<()> {
        let intent = env.new_object("android/content/Intent", "()V", &[])?;
        let cls = env.new_string("fr.aragonite.phoenix.CaptchaActivity")?;
        env.call_method(&intent, "setClassName", "(Landroid/content/Context;Ljava/lang/String;)Landroid/content/Intent;", &[(&act).into(), (&cls).into()])?;
        for (k, v) in [("sitekey", Some(sitekey)), ("rqdata", rqdata), ("out", Some(out))] {
            if let Some(v) = v {
                let (k, v) = (env.new_string(k)?, env.new_string(v)?);
                env.call_method(&intent, "putExtra", "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;", &[(&k).into(), (&v).into()])?;
            }
        }
        env.call_method(&act, "startActivity", "(Landroid/content/Intent;)V", &[(&intent).into()])?;
        Ok(())
    })();
    if r.is_err() { let _ = env.exception_describe(); let _ = env.exception_clear(); }
    std::mem::forget(act);
    r.is_ok()
}

/// Modèle et version Android réels (android.os.Build), pour l'identité client.
fn device_info(app: &AndroidApp) -> Option<(String, String, String)> {
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr() as *mut _) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let r = (|| -> jni::errors::Result<(String, String, String)> {
        let s = |env: &mut jni::JNIEnv, cls: &str, f: &str| -> jni::errors::Result<String> {
            let o = env.get_static_field(cls, f, "Ljava/lang/String;")?.l()?;
            Ok(env.get_string(&jni::objects::JString::from(o))?.into())
        };
        let model = s(&mut env, "android/os/Build", "MODEL")?;
        let maker = s(&mut env, "android/os/Build", "MANUFACTURER")?;
        let sdk = env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?.i()?;
        Ok((model, maker, sdk.to_string()))
    })();
    if r.is_err() { let _ = env.exception_clear(); }
    r.ok()
}

/// Jeton conservé dans le stockage privé de l'appli (inaccessible aux autres applis).
fn token_path(app: &AndroidApp) -> Option<std::path::PathBuf> { app.internal_data_path().map(|p| p.join("token")) }

/// Instance par défaut, avant toute saisie sur l'écran de connexion.
const INSTANCE_PAR_DEFAUT: &str = "https://fenix.aragonite.fr";

/// Instance mémorisée dans le stockage privé de l'appli.
fn instance_path(app: &AndroidApp) -> Option<std::path::PathBuf> { app.internal_data_path().map(|p| p.join("instance")) }

/// Choix du backend : fichier /data/local/tmp/phoenix-host (tests sur émulateur : adresse d'une instance),
/// sinon l'instance mémorisée, sinon l'instance par défaut.
fn config(app: &AndroidApp) -> phx_core::Config {
    if let Ok(h) = std::fs::read_to_string("/data/local/tmp/phoenix-host") {
        return phx_core::Config::fenix(h.trim());
    }
    let saved = instance_path(app).and_then(|p| std::fs::read_to_string(p).ok()).filter(|s| !s.trim().is_empty());
    phx_core::Config::fenix(saved.as_deref().unwrap_or(INSTANCE_PAR_DEFAUT))
}

#[allow(dead_code)]
fn host() -> String {
    // l'émulateur joint la machine hôte via 10.0.2.2 ; surcharge possible par fichier
    std::fs::read_to_string("/data/local/tmp/phoenix-host").map(|s| s.trim().to_string()).unwrap_or_else(|_| "10.0.2.2:8787".into())
}

#[no_mangle]
fn android_main(app: AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("phoenix"));
    log::info!("démarrage Discord Phoenix");
    // journal d'incidents : toute panique (même dans le thread réseau) y est consignée avec son emplacement
    if let Some(d) = app.internal_data_path() { phx_core::diag::set_path(d.join("incidents.txt")); }
    std::panic::set_hook(Box::new(|info| {
        let loc = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let th = std::thread::current().name().unwrap_or("?").to_string();
        phx_core::diag::report("panique", &format!("{} à {loc} (thread {th}), version {}", phx_core::diag::panic_text(info.payload()), env!("CARGO_PKG_VERSION")));
    }));
    let previous = phx_core::diag::take();
    let t_start = Instant::now();
    // identité : vrai modèle du téléphone + identifiant d'installation stable (comme device_vendor_id officiel)
    if let Some(dir) = app.internal_data_path() {
        let vid_path = dir.join("vendor_id");
        let vid = std::fs::read_to_string(&vid_path).ok().filter(|v| v.len() == 36).unwrap_or_else(|| {
            let v = phx_core::ident::uuid(); let _ = std::fs::write(&vid_path, &v); v });
        let (model, _maker, sdk) = device_info(&app).unwrap_or(("Pixel 7".into(), "Google".into(), "35".into()));
        phx_core::ident::set(&model, &sdk, &vid);
    }
    let mut cfg = config(&app);
    // Fenix : comptes, cache local et images toujours conservés dans le stockage privé
    let real = true;
    let data = app.internal_data_path();
    if real { if let Some(d) = &data { let img = d.join("img"); let _ = std::fs::create_dir_all(&img); cfg.cache_dir = Some(img); } }
    let cache_path = data.as_ref().map(|d| d.join("cache.json"));
    let mut ui = App::new(cfg, "midnight");
    ui.crash_report = previous;
    ui.font_scale = font_scale(&app).unwrap_or(1.0);
    let waker = app.create_waker();
    // réseau : reqwest et tungstenite (rustls) ; le pont OkHttp ne servait qu'à imiter l'appli officielle de Discord
    let transport: Option<std::sync::Arc<dyn phx_core::net::Transport>> = None;
    ui.connect_with(transport, move || waker.wake());
    if real {
        if let Some(t) = token_path(&app).and_then(|p| std::fs::read_to_string(p).ok()) {
            if let Some(jeton) = ui.restaurer_comptes(&t) {
                // cache local d'abord : l'accueil s'affiche sans attendre le réseau
                let t0 = Instant::now();
                if let Some(b) = cache_path.as_ref().and_then(|p| std::fs::read(p).ok()) {
                    if ui.load_cache(&b) { log::info!("cache local chargé en {} ms ({} Ko)", t0.elapsed().as_millis(), b.len() / 1024); }
                }
                ui.login_with_token(&jeton);
            }
        }
    }
    let mut gfx: Option<Gfx> = None;
    let mut density = app.config().density().map(|d| d as f32 / 160.0).unwrap_or(2.625);
    let mut dirty = true;
    let mut animating = false;
    let mut last = Instant::now();
    let mut kb_shown = false;
    // clavier : lien InputConnection (PhoenixActivity) ; repli sur l'ancien mode touche par touche
    let ime = ime::Ime::new(&app);
    if ime.is_none() { log::warn!("lien clavier indisponible : mode touches"); }
    // sélecteur de fichiers système (pièces jointes)
    let picker = picker::Picker::new(&app);
    // galerie du panneau « + » (permission médias, MediaStore, miniatures : galerie.rs / Galerie.java)
    let galerie = galerie::Galerie::new(&app);
    if galerie.is_some() { ui.gallery_enable(); }
    // liens Discord et partage vers l'appli (intents VIEW / SEND, intents.rs) ; Java livre l'intent de lancement
    intents::init(&app);
    // médias : lecteur audio, galerie, partage, vidéo (media.rs / Media.java) ; pincement à deux doigts
    let media = media::Media::new(&app);
    if let Some(d) = media::Media::dir(&app) { ui.set_media_dir(d); }
    ui.set_video_decoder(media.is_some());
    let mut pinch = media::Pinch::default();
    let mut ime_field: Option<(i32, String)> = None; // champ et texte tels que connus du clavier
    let mut quit = false;
    let mut combining: Option<char> = None;
    let mut first_frame = true;
    let mut captcha_file: Option<std::path::PathBuf> = None;
    let mut save_now = false;
    let mut last_save = Instant::now();
    let periode = Duration::from_secs(6 * 3600);
    let mut prochaine = Instant::now();
    let mut ouverte = false;
    while !quit {
        let timeout = if animating || dirty || ui.gallery_pending() { Some(Duration::ZERO) } else if ouverte && !ui.maj.occupe { Some(prochaine.saturating_duration_since(Instant::now())) } else { None };
        // travail différé de l'interface (accusé de lecture en attente) : réveil à l'échéance
        let timeout = match (timeout, ui.prochain_reveil()) { (Some(a), Some(b)) => Some(a.min(b)), (None, b) => b, (a, None) => a };
        app.poll_events(timeout, |ev| match ev {
            PollEvent::Main(m) => match m {
                MainEvent::InitWindow { .. } => {
                    if let Some(w) = app.native_window() { gfx = Some(Gfx::new(&w)); dirty = true; }
                }
                MainEvent::TerminateWindow { .. } => { if let Some(g) = gfx.take() { g.destroy(); } }
                MainEvent::WindowResized { .. } | MainEvent::ContentRectChanged { .. } | MainEvent::RedrawNeeded { .. } => dirty = true,
                MainEvent::ConfigChanged { .. } => { density = app.config().density().map(|d| d as f32 / 160.0).unwrap_or(density); dirty = true; }
                MainEvent::Resume { .. } => { ouverte = true; ui.au_premier_plan(); }
                MainEvent::Pause => { ouverte = false; save_now = true; ui.track("app_background", serde_json::json!({})); }
                MainEvent::SaveState { .. } | MainEvent::Stop => save_now = true,
                MainEvent::Destroy => { save_now = true; quit = true; }
                _ => {}
            },
            PollEvent::Wake => dirty = true,
            _ => {}
        });
        if let Ok(mut it) = app.input_events_iter() {
            loop {
                let more = it.next(|e| match e {
                    InputEvent::MotionEvent(me) => {
                        let p = me.pointer_at_index(me.pointer_index());
                        let (x, y) = (p.x() / density, p.y() / density);
                        let pts: Vec<(f32, f32)> = (0..me.pointer_count().min(2)).map(|i| { let q = me.pointer_at_index(i); (q.x() / density, q.y() / density) }).collect();
                        if let Some(i) = pinch.motion(&pts, me.action()) { ui.input(i); dirty = true; return InputStatus::Handled; }
                        if pinch.active() { return InputStatus::Handled; }
                        match me.action() {
                            MotionAction::Down => ui.input(Input::Down { x, y }),
                            MotionAction::Move => ui.input(Input::Move { x, y }),
                            MotionAction::Up => ui.input(Input::Up { x, y }),
                            MotionAction::Cancel => ui.input(Input::Cancel),
                            _ => {}
                        }
                        dirty = true;
                        InputStatus::Handled
                    }
                    InputEvent::KeyEvent(ke) => {
                        if ke.action() != KeyAction::Down { return InputStatus::Handled; }
                        dirty = true;
                        match ke.key_code() {
                            Keycode::Back => { if !ui.back() { quit = true; } }
                            Keycode::Del => ui.input(Input::Backspace),
                            Keycode::Enter => ui.input(Input::Enter),
                            _ => {
                                if let Ok(map) = app.device_key_character_map(ke.device_id()) {
                                    match map.get(ke.key_code(), ke.meta_state()) {
                                        Ok(KeyMapChar::Unicode(ch)) => {
                                            let ch = match combining.take() { Some(acc) => map.get_dead_char(acc, ch).ok().flatten().unwrap_or(ch), None => ch };
                                            ui.text_input(&ch.to_string());
                                        }
                                        Ok(KeyMapChar::CombiningAccent(acc)) => combining = Some(acc),
                                        _ => {}
                                    }
                                }
                            }
                        }
                        InputStatus::Handled
                    }
                    _ => InputStatus::Unhandled,
                });
                if !more { break; }
            }
        }
        dirty |= ui.pump();
        if let Some((key, rq)) = ui.captcha_request.take() {
            if let Some(p) = app.internal_data_path().map(|d| d.join("captcha")) {
                let _ = std::fs::remove_file(&p);
                if start_captcha(&app, &key, rq.as_deref(), &p.to_string_lossy()) { captcha_file = Some(p); } else { ui.captcha_result(None); }
            }
        }
        if let Some(p) = &captcha_file {
            if let Ok(t) = std::fs::read_to_string(p) {
                let _ = std::fs::remove_file(p);
                captcha_file = None;
                ui.captcha_result(Some(t.trim().to_string()));
                dirty = true;
            }
        }
        if let Some(inst) = ui.instance_a_sauver.take() {
            if let Some(p) = instance_path(&app) {
                if std::fs::write(&p, &inst).is_err() { log::error!("Échec de sauvegarde de l'instance"); }
            }
            // le cache local appartient à l'ancienne instance
            if let Some(p) = &cache_path { let _ = std::fs::remove_file(p); }
        }
        if real && ui.comptes_modifies {
            if let (Some(p), Some(contenu)) = (token_path(&app), ui.fichier_comptes()) {
                let tmp = p.with_extension("tmp");
                if std::fs::write(&tmp, contenu).and_then(|_| std::fs::rename(&tmp, &p)).is_ok() {
                    ui.comptes_modifies = false;
                } else { log::error!("Échec de sauvegarde des comptes"); }
            }
        }
        // cache local : à la mise en arrière-plan, et toutes les 2 min pendant l'usage
        if real && (save_now || (ui.store.ready && last_save.elapsed().as_secs() > 120)) {
            save_now = false; last_save = Instant::now();
            if let (Some(p), Some(b)) = (&cache_path, ui.cache_bytes()) {
                let tmp = p.with_extension("tmp");
                if std::fs::write(&tmp, &b).is_ok() { let _ = std::fs::rename(&tmp, p); }
            }
        }
        if std::mem::take(&mut ui.effacer_cache) {
            if let Some(p) = &cache_path { let _ = std::fs::remove_file(p); }
        }
        if let (Some(ime), Some(t)) = (&ime, ui.copy_request.take()) { ime.copy(&t); }
        if let (Some(ime), Some(u)) = (&ime, ui.take_url_request()) { ime.open_url(&u); }
        if let (Some(ime), Some(t)) = (&ime, ui.share_request.take()) { ime.share_text(&t); }
        if let Some(k) = ui.take_pick_request() {
            match &picker { Some(p) => p.open(k), None => log::error!("sélecteur de fichiers indisponible") }
        }
        if let Some(g) = &galerie { for r in ui.take_gallery_requests() { g.run(r); } }
        for m in galerie::Galerie::drain() {
            match m {
                galerie::Msg::Etat(e) => ui.gallery_state(e),
                galerie::Msg::Items { offset, items, fin } => ui.gallery_items(offset, items, fin),
                galerie::Msg::Thumb { id, bytes } => ui.gallery_thumb(id, bytes),
            }
            dirty = true;
        }
        for inc in intents::drain() {
            match inc {
                intents::Incoming::Maj(0, json) => ui.maj.resultat(&json),
                intents::Incoming::Maj(1, texte) => ui.maj.message = texte,
                intents::Incoming::Maj(3, texte) if texte == "accord" => {
                    ui.maj.occupe = false;
                    ui.maj.installer = true;
                }
                intents::Incoming::Maj(_, texte) => ui.maj.erreur(&texte),
                intents::Incoming::Link(u) => { ui.open_link(&u); }
                intents::Incoming::Share { text, files } => ui.shared(text, files),
            }
            dirty = true;
        }
        let demander = std::mem::take(&mut ui.maj.rechercher);
        let installer = std::mem::take(&mut ui.maj.installer);
        if !ui.maj.occupe && (installer || demander || (ouverte && Instant::now() >= prochaine)) {
            let paquet = if installer { ui.maj.disponible.as_ref() } else { None };
            let (url, empreinte) = if let Some(m) = paquet {
                ui.maj.message = "Préparation…".into();
                (m.url.as_str(), m.sha256.as_str())
            } else {
                prochaine = Instant::now() + periode;
                ui.maj.disponible = None;
                if demander { ui.maj.message = "Recherche en cours…".into(); }
                (phx_ui::maj::URL, "")
            };
            ui.maj.occupe = true;
            if intents::mise_a_jour(&app, url, empreinte).is_err() { ui.maj.erreur("Mise à jour indisponible"); }
            dirty = true;
        }
        for sel in picker::Picker::drain() {
            for (name, size) in sel.too_large { ui.file_too_large(&name, size); }
            ui.files_picked(sel.files);
            dirty = true;
        }
        if let Some(m) = &media {
            for r in ui.take_media_requests() { m.run(r); }
            for (k, st, pos, dur) in media::Media::drain() { ui.media_state(&k, st, pos, dur); dirty = true; }
            for (k, msg) in media::Media::drain_gifv() {
                match msg {
                    media::GifvMsg::Frame { w, h, rgba } => ui.gifv_frame(&k, w, h, &rgba),
                    media::GifvMsg::Error => ui.gifv_error(&k),
                    media::GifvMsg::Stopped => ui.gifv_arret(&k),
                }
                dirty = true;
            }
        }
        if let Some(ime) = &ime {
            for e in ime::Ime::drain() {
                match e {
                    ime::ImeEvent::State(t) => { ui.ime_state(&t); if let Some(f) = &mut ime_field { f.1 = t; } }
                    ime::ImeEvent::Action => ui.input(Input::Enter),
                }
                dirty = true;
            }
            let cur = ui.ime_field();
            match (&ime_field, &cur) {
                (None, Some((k, t))) => { ime.show(*k, t); kb_shown = true; }
                (Some((k0, _)), Some((k, t))) if k0 != k => ime.show(*k, t),
                (Some((_, t0)), Some((_, t))) if t0 != t => ime.set_text(t), // texte changé côté appli (envoi…)
                (Some(_), None) => { ime.hide(); kb_shown = false; }
                _ => {}
            }
            ime_field = cur;
        } else if ui.wants_keyboard() != kb_shown {
            kb_shown = ui.wants_keyboard();
            if kb_shown { app.show_soft_input(true); } else { app.hide_soft_input(false); }
        }
        let Some(g) = gfx.as_mut() else { continue };
        if !(dirty || animating) { continue; }
        if let Some(w) = app.native_window() { g.resize(w.width(), w.height()); }
        ui.w = g.w as f32 / density; ui.h = g.h as f32 / density; ui.density = density;
        if let Some((st, sb, ib)) = insets(&app) {
            ui.inset_top = st as f32 / density;
            ui.inset_bottom = sb as f32 / density;
            let kb = if ib > sb { ib as f32 / density } else { 0.0 };
            if (kb - ui.keyboard).abs() > 0.5 { ui.keyboard = kb; }
            // le clavier s'anime : on continue de redessiner tant qu'il est visible ou attendu
            if kb_shown && kb == 0.0 || (kb > 0.0 && !kb_shown) { animating = true; }
        }
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f32();
        last = now;
        let c = g.sk.canvas();
        c.save();
        c.scale((density, density));
        animating = ui.frame(c, dt);
        c.restore();
        g.gr.flush_and_submit();
        let _ = g.egl.swap_buffers(g.display, g.surface);
        if first_frame { first_frame = false; log::info!("première image en {} ms", t_start.elapsed().as_millis()); }
        dirty = false;
    }
    if let Some(g) = gfx.take() { g.destroy(); }
}
