//! Outil de bureau : captures headless déterministes (pour le diff pixel et le dashboard).
//! phx-desktop shot <scène> <sortie.png> [--host 127.0.0.1:8787] [--w 1080 --h 2400 --density 2.625] [--theme dark]
use phx_ui::app::{App, Input};
use skia_safe::{surfaces, EncodedImageFormat};
use std::time::{Duration, Instant};

fn arg(args: &[String], k: &str, d: &str) -> String {
    args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned().unwrap_or_else(|| d.into())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 || args[1] != "shot" { eprintln!("usage: phx-desktop shot <scène> <sortie.png> [options]"); std::process::exit(2); }
    let scene = args[2].clone(); let out = args[3].clone();
    let host = arg(&args, "--host", "127.0.0.1:8787");
    let (pw, ph): (i32, i32) = (arg(&args, "--w", "1080").parse().unwrap(), arg(&args, "--h", "2400").parse().unwrap());
    let density: f32 = arg(&args, "--density", "2.625").parse().unwrap();
    let theme: &'static str = Box::leak(arg(&args, "--theme", "dark").into_boxed_str());
    // --host discord : vrai Discord en lecture seule, jeton lu dans .secrets/test-token (jamais affiché)
    // --host fenix:<adresse> : instance Fenix, jeton lu dans --token-file
    let fenix = host.strip_prefix("fenix:").map(str::to_string);
    let real = host == "discord";
    let cfg = if let Some(f) = &fenix { phx_core::Config::fenix(f) } else if real { phx_core::Config::discord() } else { phx_core::Config::local(&host) };
    let token = if fenix.is_some() { std::fs::read_to_string(arg(&args, "--token-file", ".secrets/fenix-token")).expect("jeton").trim().to_string() } else if real { std::fs::read_to_string(arg(&args, "--token-file", ".secrets/test-token")).expect("jeton de test").trim().to_string() } else { "phoenix-test-token".into() };
    let mut app = App::new(cfg, theme);
    app.w = pw as f32 / density; app.h = ph as f32 / density;
    app.inset_top = arg(&args, "--inset-top", "32").parse().unwrap();
    app.inset_bottom = arg(&args, "--inset-bottom", "24").parse().unwrap();
    app.cursor_blink = false;
    app.font_scale = arg(&args, "--font-scale", "1.0").parse().unwrap();
    if let Ok(n) = arg(&args, "--now", "").parse::<i64>() { app.frozen_time = Some(n); }
    app.connect(|| {});
    let mut surface = surfaces::raster_n32_premul((pw, ph)).unwrap();
    let mut render = |app: &mut App, frames: usize| {
        for _ in 0..frames {
            app.pump();
            let c = surface.canvas();
            c.save(); c.scale((density, density));
            app.frame(c, 1.0 / 60.0);
            c.restore();
        }
    };
    let wait = |app: &mut App, cond: &dyn Fn(&App) -> bool, secs: u64| {
        let t = Instant::now();
        while !cond(app) && t.elapsed() < Duration::from_secs(secs) { app.pump(); std::thread::sleep(Duration::from_millis(10)); }
    };
    let tap = |app: &mut App, x: f32, y: f32| { app.input(Input::Down { x, y }); app.input(Input::Up { x, y }); };
    // Le sujet du commit et l'URL du manifeste peuvent eux-mêmes contenir un « + ».
    let mut reste = scene.as_str();
    let mut steps = Vec::new();
    while !reste.is_empty() {
        let fin = if let Some(json) = reste.strip_prefix("update:") {
            let mut valeurs = serde_json::Deserializer::from_str(json).into_iter::<serde_json::Value>();
            valeurs.next().expect("manifeste absent").expect("manifeste JSON invalide");
            "update:".len() + valeurs.byte_offset()
        } else {
            reste.find('+').unwrap_or(reste.len())
        };
        steps.push(&reste[..fin]);
        reste = if fin == reste.len() { "" } else { reste[fin..].strip_prefix('+').expect("séparateur de scène") };
    }
    for s in &steps {
        match *s {
            s if s.starts_with("update:") => app.maj.resultat(&s[7..]),
            "landing" => {}
            "comptes-demo" if !real => {
                // Modèles locaux pour les captures sans écoute réseau.
                let modele = serde_json::json!({ "actif": "1", "entrees": [
                    { "profil": { "id": "1", "username": "camille", "global_name": "Camille" }, "jeton": "" },
                    { "profil": { "id": "4194304", "username": "lou", "global_name": "Lou" }, "jeton": "" }
                ] });
                app.restaurer_comptes(&modele.to_string());
                for (i, octets) in [include_bytes!("../../../assets/cdn/embed/avatars/0.png").as_slice(),
                    include_bytes!("../../../assets/cdn/embed/avatars/1.png").as_slice()].into_iter().enumerate() {
                    let url = format!("http://{host}/cdn/embed/avatars/{i}.png");
                    app.handle_event(phx_core::Event::Image { url, bytes: Some(octets.to_vec()) });
                }
                app.ouvrir_comptes();
            }
            "instructions-demo" if !real => {
                app.screen = phx_ui::app::Screen::Login;
                app.handle_event(phx_core::Event::InstructionsEnvoyees);
            }
            "insc" => { app.acc_demo(0); }
            "insc-mail" => { app.acc_demo(1); }
            "login" => { app.screen = phx_ui::app::Screen::Login; }
            "login-filled" => { app.screen = phx_ui::app::Screen::Login; app.login_id = "clem@exemple.fr".into(); app.login_pw = "motdepasse".into(); app.focus = phx_ui::app::Focus::LoginPassword; }
            "connect" | "servers" => {
                app.login_with_token(&token);
                wait(&mut app, &|a| a.store.ready, 20);
                // laisse arriver READY_SUPPLEMENTAL, les aperçus et les images
                let t = Instant::now(); while t.elapsed() < Duration::from_millis(if real { 4000 } else { 300 }) { app.pump(); render(&mut app, 1); std::thread::sleep(Duration::from_millis(30)); }
            }
            // cache local : sauvegarde, puis nouvelle appli sans réseau restaurée depuis le cache
            "recache" => {
                let b = app.cache_bytes().expect("cache");
                eprintln!("cache : {} Ko", b.len() / 1024);
                let mut fresh = App::new(phx_core::Config::local(&host), theme); // pas de connect() : aucun réseau
                fresh.w = app.w; fresh.h = app.h; fresh.inset_top = app.inset_top; fresh.inset_bottom = app.inset_bottom;
                fresh.cursor_blink = false; fresh.font_scale = app.font_scale; fresh.frozen_time = app.frozen_time;
                let t = Instant::now();
                assert!(fresh.load_cache(&b), "cache illisible");
                eprintln!("restauration : {} µs", t.elapsed().as_micros());
                // les images restent servies par le faux backend : on recopie celles déjà chargées
                fresh.share_images_from(&mut app);
                app = fresh;
            }
            // injecte des messages (fichier JSON) dans le salon ouvert, comme une réponse de l'API
            s if s.starts_with("inject:") => {
                let v: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&s[7..]).unwrap()).unwrap();
                let mut ms: Vec<phx_model::Message> = v.into_iter().filter_map(|m| serde_json::from_value(m).ok()).collect();
                let ch = app.chat.expect("salon ouvert");
                for m in &mut ms { m.channel_id = ch; }
                ms.reverse();
                app.handle_event(phx_core::Event::Messages { channel: ch, before: None, messages: ms });
            }
            // réponse 429 (code 20016) simulée à un envoi dans le salon ouvert : slow429:<secondes>:<texte>
            s if s.starts_with("slow429:") => {
                let (secs, txt) = s[8..].split_once(':').unwrap_or((&s[8..], "Salut"));
                let ch = app.chat.expect("salon ouvert");
                app.store.push_local(ch, txt.to_string(), "slow429".into());
                app.handle_event(phx_core::Event::SlowMode { nonce: "slow429".into(), retry_after: secs.parse().unwrap_or(5.0) });
            }
            s if s.starts_with("membres:") => { app.membres_test(&s[8..]); wait(&mut app, &|_| false, 1); }
            s if s.starts_with("nouveau") => { app.nouveau_test(&s[7..]); wait(&mut app, &|_| false, 1); }
            "details" => { app.details_dm_test(); wait(&mut app, &|_| false, 1); }
            "members" => { app.ouvrir_membres_test(); wait(&mut app, &|a| a.membres_chargees(), 10); }
            "tiroir-srv-plein" => { app.ouvrir_tiroir_srv_plein_test(); wait(&mut app, &|_| false, 1); }
            s if s.starts_with("defil-tiroir:") => { render(&mut app, 1); app.defil_tiroir_test(s[13..].parse().unwrap_or(0.0)); }
            s if s.starts_with("defil-reglages:") => { render(&mut app, 1); app.defil_reglages_test(s[15..].parse().unwrap_or(0.0)); }
            "tiroir-srv" => { app.ouvrir_tiroir_srv_test(); wait(&mut app, &|_| false, 1); }
            // aperçu d'un tag de serveur : tag:<id serveur>:<texte> ; tag-donnees:<id> pose ce tag sur tous les utilisateurs et auteurs de messages
            s if s.starts_with("tag-donnees:") => { app.tag_donnees_test(s[12..].parse().unwrap_or(0)); }
            s if s.starts_with("tag:") => { let (g, t) = s[4..].split_once(':').unwrap_or((&s[4..], "TAG")); app.tag_apercu_test(g.parse().unwrap_or(0), t); wait(&mut app, &|_| false, 1); }
            // écran des badges du profil déjà ouvert (étape « profil:<rang> » avant) : badges ou badges:<k> (feuille du k-ième badge)
            s if s.starts_with("badges") => {
                wait(&mut app, &|a| a.profil_charge(), 10);
                app.badges_test(s[6..].strip_prefix(':').and_then(|k| k.parse().ok()));
                wait(&mut app, &|_| false, 1);
            }
            "invite" => { app.ouvrir_invitation_test(); wait(&mut app, &|_| false, 1); }
            "invite-settings" => { app.ouvrir_reglages_invitation_test(); }
            "dms" => { app.tab = phx_ui::app::Tab::Messages; }
            "settings" | "account" => { app.tab = phx_ui::app::Tab::You; app.ouvrir_parametres(*s == "account"); }
            s if s.starts_with("nitro") => { app.tab = phx_ui::app::Tab::You; app.nitro_test(s); }
            "you" => { app.tab = phx_ui::app::Tab::You; }
            "notifs" => { app.tab = phx_ui::app::Tab::Notifications; }
            s if s.starts_with("guild") => {
                let n: usize = s[5..].parse().unwrap_or(0);
                let id = app.store.guilds.get(n).map(|g| g.id);
                if let Some(id) = id { let y = app.inset_top + 8.0 + 56.0 + 10.0 + n as f32 * 56.0 + 24.0; tap(&mut app, 36.0, y); let _ = id; }
            }
            s if s.starts_with("chat") => {
                // ouvre le n-ième salon texte du serveur sélectionné (ou le n-ième MP en onglet Messages)
                let n: usize = s[4..].parse().unwrap_or(0);
                let ch = if app.tab == phx_ui::app::Tab::Messages { app.store.dms.get(n).map(|c| c.id) } else {
                    let g = app.store.guilds.iter().find(|g| Some(g.id) == app.store.guilds.first().map(|x| x.id)).cloned();
                    g.and_then(|g| { let mut v: Vec<_> = g.channels.iter().filter(|c| c.kind == phx_model::ChannelType::GuildText).cloned().collect(); v.sort_by_key(|c| (c.parent_id, c.position)); v.get(n).map(|c| c.id) })
                };
                if let Some(ch) = ch {
                    app.open_channel(ch);
                    wait(&mut app, &|a| a.store.messages.get(&ch).map(|m| m.loaded).unwrap_or(false), 10);
                }
            }
            s if s.starts_with("open:") => {
                let id = phx_model::Id(s[5..].parse().unwrap());
                app.open_channel(id);
                wait(&mut app, &|a| a.store.messages.get(&id).map(|m| m.loaded).unwrap_or(false), 10);
            }
            // indicateur de saisie factice : quelqu'un d'autre écrit dans le salon ouvert (capture)
            "typing-demo" => {
                if let Some(ch) = app.chat {
                    let me = app.store.me.as_ref().map(|u| u.id);
                    if let Some(u) = app.store.users.values().find(|u| Some(u.id) != me).map(|u| u.id) {
                        app.store.typing.entry(ch).or_default().push((u, Instant::now()));
                    }
                }
            }
            s if s.starts_with("compose:") => { app.composer = s[8..].to_string(); }
            // appui long / toucher à des coordonnées en dp : hold:x,y  tap:x,y
            // captures du rail : met les serveurs 1 et 2 dans un dossier (données locales, aucune écriture)
            "rail-dossier" => {
                let ids: Vec<phx_model::Id> = app.store.guilds.iter().take(3).map(|g| g.id).collect();
                if ids.len() == 3 {
                    let reste: Vec<phx_model::GuildFolder> = app.store.folders.iter().filter(|f| !f.guild_ids.iter().any(|g| ids[1..].contains(g))).cloned().collect();
                    let mut v = reste;
                    v.insert(0, phx_model::GuildFolder { id: Some(4242), name: Some("Amis".into()), color: Some(0x57f287), guild_ids: ids[1..].to_vec() });
                    app.store.folders = v; app.store.version += 1;
                }
            }
            // glisser dans le rail : drag:x1,y1,x2,y2 (appui long, déplacement, le doigt reste posé)
            s if s.starts_with("drag:") => {
                let v: Vec<f32> = s[5..].split(',').filter_map(|x| x.parse().ok()).collect();
                render(&mut app, 1);
                app.input(Input::Down { x: v[0], y: v[1] });
                let t = Instant::now(); while t.elapsed() < Duration::from_millis(500) { render(&mut app, 1); std::thread::sleep(Duration::from_millis(20)); }
                for k in 1..=6 { let f = k as f32 / 6.0; app.input(Input::Move { x: v[0] + (v[2] - v[0]) * f, y: v[1] + (v[3] - v[1]) * f }); render(&mut app, 1); }
            }
            // geste de feuille du bas : geste:x1,y1,x2,y2[,lent|vite|garde] (appui, déplacement ; relâché sauf `garde`, vitesse selon l'option)
            s if s.starts_with("geste:") => {
                let champs: Vec<&str> = s[6..].split(',').collect();
                let v: Vec<f32> = champs.iter().filter_map(|x| x.parse().ok()).collect();
                let (pas, pause) = if champs.contains(&"vite") { (4, 6) } else { (10, 40) };
                render(&mut app, 1);
                app.input(Input::Down { x: v[0], y: v[1] });
                for k in 1..=pas { let f = k as f32 / pas as f32; app.input(Input::Move { x: v[0] + (v[2] - v[0]) * f, y: v[1] + (v[3] - v[1]) * f }); render(&mut app, 1); std::thread::sleep(Duration::from_millis(pause)); }
                if !champs.contains(&"garde") { app.input(Input::Up { x: v[2], y: v[3] }); }
            }
            // retour (touche Retour du système) : referme le chat ouvert
            "retour" => { app.input(Input::Back); app.settle(); render(&mut app, 1); }
            "lache" => { app.input(Input::Up { x: 0.0, y: 0.0 }); }
            "drop" => { let (x, y) = (0.0, 0.0); app.input(Input::Up { x, y }); }
            s if s.starts_with("hold:") || s.starts_with("tap:") => {
                let (k, xy) = s.split_once(':').unwrap();
                let (x, y) = xy.split_once(',').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())).unwrap();
                render(&mut app, 1); // zones touchables à jour après settle()
                app.input(Input::Down { x, y });
                if k == "hold" { let t = Instant::now(); while t.elapsed() < Duration::from_millis(500) { render(&mut app, 1); std::thread::sleep(Duration::from_millis(20)); } }
                app.input(Input::Up { x, y });
            }
            s if s.starts_with("text:") => { if app.focus == phx_ui::app::Focus::None && app.chat.is_some() { app.focus = phx_ui::app::Focus::Composer; } app.text_input(&s[5..]); }
            // attente (ms) en continuant de traiter le réseau : réponses aux clics, MESSAGE_UPDATE…
            s if s.starts_with("wait:") => {
                let ms: u64 = s[5..].parse().unwrap_or(500);
                let t = Instant::now(); while t.elapsed() < Duration::from_millis(ms) { render(&mut app, 1); std::thread::sleep(Duration::from_millis(20)); }
            }
            // touche Entrée (validation de la saisie : recherche, compositeur…)
            "enter" => app.input(Input::Enter),
            // défilement (molette) : scroll:-600 remonte dans le chat
            s if s.starts_with("scroll:") => { render(&mut app, 1); app.input(Input::Wheel { dy: s[7..].parse().unwrap_or(0.0) }); }
            // simule un fichier choisi dans le sélecteur système
            s if s.starts_with("attach:") => {
                let path = std::path::Path::new(&s[7..]);
                let bytes = std::fs::read(path).expect("fichier à joindre");
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "fichier".into());
                let mime = phx_ui::app::attach::mime_of(&name).to_string();
                app.files_picked(vec![phx_ui::app::attach::Picked { name, mime, bytes }]);
            }
            "attach-menu" => app.open_attach_menu(),
            // galerie simulée dans le panneau « + » : gal:0 accordée, gal:1 partielle, gal:2 refusée, gal:3 refus définitif
            s if s.starts_with("gal:") => app.gallery_demo(s[4..].parse().unwrap_or(0)),
            // envoi (texte + pièces jointes) ; « send » attend la fin de l'upload, « send-nowait » montre l'attente
            "send" | "send-nowait" => {
                app.send_composer();
                if *s == "send" { wait(&mut app, &|a| a.uploads_in_flight() == 0 && a.store.pending.is_empty(), 15); }
            }
            // lien Discord touché ou ouvert depuis l'extérieur (invitation, salon, message)
            s if s.starts_with("link:") => { app.open_link(&s[5..]); wait(&mut app, &|a| !a.test_waiting(), 3); let t = Instant::now(); while t.elapsed() < Duration::from_millis(400) { app.pump(); std::thread::sleep(Duration::from_millis(10)); } }
            // partage vers l'appli : share:<texte> (ou share:<texte>|<fichier>,<fichier>)
            s if s.starts_with("share:") => {
                let (txt, fich) = s[6..].split_once('|').unwrap_or((&s[6..], ""));
                let files = fich.split(',').filter(|p| !p.is_empty()).map(|p| {
                    let path = std::path::Path::new(p);
                    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "fichier".into());
                    phx_ui::app::attach::Picked { mime: phx_ui::app::attach::mime_of(&name).to_string(), name, bytes: std::fs::read(path).expect("fichier partagé") }
                }).collect();
                app.shared(txt.to_string(), files);
            }
            "type" => { app.focus = phx_ui::app::Focus::Composer; app.text_input("Salut, ceci est un **test**"); }
            // visionneuse et lecture audio simulée (zoom:<f>, pan:<dx>,<dy>, swipe:<dx>, chrome, play:<n>:<frac>, pause:<n>:<frac>)
            // commandes slash : slash:<commande [sous-commande]>, slash:valeur:<texte>, slash:option:<nom>, slash:envoyer
            other if app.slash_test_step(other) => { let t = Instant::now(); while t.elapsed() < Duration::from_millis(500) { app.pump(); render(&mut app, 1); std::thread::sleep(Duration::from_millis(20)); } }
            // applications connectées (applis, applis:detail[:n], applis:perm, applis:ajouter)
            other if app.applis_test_step(other) => { let t = Instant::now(); while t.elapsed() < Duration::from_millis(700) { app.pump(); render(&mut app, 1); std::thread::sleep(Duration::from_millis(20)); } }
            other if app.conf_test_step(other) => { let t = Instant::now(); while t.elapsed() < Duration::from_millis(500) { app.pump(); render(&mut app, 1); std::thread::sleep(Duration::from_millis(20)); } }
            other if app.fav_test_step(other) => {}
            other if app.profile_test_step(other) => {}
            // menus contextuels (menu:salon[:n], menu:mp[:n], menu:serveur[:n], menu:plein, menu:mi, menu:defil:<dp>)
            other if app.menus_test_step(other) => {}
            other if app.modo_test_step(other) => {}
            other if app.media_test_step(other) => {}
            // panneau « + » : medias:sondage[:question[:rep|rep]], medias:duree, medias:programmer, medias:fil[:nom[:message]], medias:apps, medias:post, medias:creer-fil
            other if app.medias_test_step(other) => { let t = Instant::now(); while t.elapsed() < Duration::from_millis(600) { app.pump(); render(&mut app, 1); std::thread::sleep(Duration::from_millis(20)); } }
            // création de serveur (creer, creer:rejoindre[:lien], creer:genre, creer:perso[:nom], creer:erreur:<texte>, creer:icone:<fichier>)
            other if app.creer_test_step(other) => {}
            // gestion des salons (salons:creer[:categorie|vocal|prive|cat], salons:modifier:<salon>, salons:suppr:<salon>, salons:nom:<texte>, salons:erreur:<texte>, salons:valider, salons:dupliquer:<salon>)
            other if app.salons_test_step(other) => { let t = Instant::now(); while t.elapsed() < Duration::from_millis(300) { app.pump(); render(&mut app, 1); std::thread::sleep(Duration::from_millis(20)); } }
            other if app.ps_test_step(other) => {}
            // événements planifiés (evts, evts:detail, evts:vide, evts:creer:<étape>[:vocal|ext], evts:pick:<salon|date|heure|freq>)
            other if app.evts_test_step(other) => {}
            // candidature d'adhésion (cand:form[:regles|:complet][:rempli], cand:attente, cand:refus, cand:rail)
            other if app.cand_test_step(other) => {}
            // sélecteur du compositeur (pick:emoji, pick:gif[:une|:<recherche>], pick:stickers[:<recherche>])
            other if app.pick_test_step(other) => { wait(&mut app, &|a| !a.test_waiting(), 3); let t = Instant::now(); while t.elapsed() < Duration::from_millis(900) { app.pump(); std::thread::sleep(Duration::from_millis(10)); } }
            // écrans Amis et profil (voir App::test_step)
            other if app.test_step(other) => {
                wait(&mut app, &|a| !a.test_waiting(), 5);
                let t = Instant::now(); while t.elapsed() < Duration::from_millis(150) { app.pump(); std::thread::sleep(Duration::from_millis(10)); }
            }
            s if s.starts_with("tap:") => {
                let v: Vec<f32> = s[4..].split(',').filter_map(|x| x.parse().ok()).collect();
                // zones touchables à jour (la dernière image précède settle())
                render(&mut app, 1);
                if v.len() == 2 { tap(&mut app, v[0], v[1]); }
                let t = Instant::now(); while t.elapsed() < Duration::from_millis(300) { app.pump(); std::thread::sleep(Duration::from_millis(10)); }
            }
            other => eprintln!("étape inconnue : {other}"),
        }
        render(&mut app, 2);
        app.settle();
    }
    // laisse arriver les avatars
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(400) { render(&mut app, 1); std::thread::sleep(Duration::from_millis(20)); }
    app.settle();
    let t0 = Instant::now();
    render(&mut app, 1);
    let frame_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let img = surface.image_snapshot();
    let data = img.encode(None, EncodedImageFormat::PNG, None).unwrap();
    std::fs::write(&out, data.as_bytes()).unwrap();
    println!("{out} ({pw}x{ph}) image {frame_ms:.2} ms");
}
