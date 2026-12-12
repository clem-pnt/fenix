//! Éditeur protobuf brut pour `PreloadedUserSettings` (réglages du compte).
//!
//! Lecture et écriture du format filaire champ par champ, en conservant les champs inconnus
//! octet pour octet. Aucune dépendance de schéma : on adresse un champ par un chemin de numéros
//! (ex. `[8, 32]` = `privacy(8).profile_visibility(32)`).
//!
//! Règle d'écriture de l'API : un PATCH remplace un champ de premier niveau ENTIER. On renvoie donc
//! toujours le message de premier niveau complet (`partial_patch`), jamais un sous-message partiel.

/// Un champ du format filaire. `data` = octets bruts de la charge utile (varint tel quel, 4 ou 8
/// octets pour fixed, contenu sans préfixe de longueur pour les champs à longueur).
#[derive(Clone, Debug, PartialEq)]
pub struct Field { pub num: u32, pub wire: u8, pub data: Vec<u8> }

fn read_varint(b: &[u8], pos: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for i in 0..10 {
        let byte = *b.get(*pos)?;
        *pos += 1;
        v |= ((byte & 0x7f) as u64).checked_shl(7 * i as u32)?;
        if byte & 0x80 == 0 { return Some(v); }
    }
    None
}

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    loop { let b = (v & 0x7f) as u8; v >>= 7; if v == 0 { out.push(b); break; } out.push(b | 0x80); }
}

/// Décode un message. `None` si le tampon est invalide ou contient des groupes (non gérés : on refuse d'éditer).
pub fn parse(b: &[u8]) -> Option<Vec<Field>> {
    let mut pos = 0;
    let mut out = vec![];
    while pos < b.len() {
        let key = read_varint(b, &mut pos)?;
        let (num, wire) = ((key >> 3) as u32, (key & 7) as u8);
        if num == 0 { return None; }
        let data = match wire {
            0 => { let s = pos; read_varint(b, &mut pos)?; b[s..pos].to_vec() }
            1 => { let d = b.get(pos..pos + 8)?.to_vec(); pos += 8; d }
            5 => { let d = b.get(pos..pos + 4)?.to_vec(); pos += 4; d }
            2 => {
                let n = read_varint(b, &mut pos)? as usize;
                let end = pos.checked_add(n)?;
                let d = b.get(pos..end)?.to_vec(); pos = end; d
            }
            _ => return None,
        };
        out.push(Field { num, wire, data });
    }
    Some(out)
}

pub fn encode(fields: &[Field]) -> Vec<u8> {
    let mut out = vec![];
    for f in fields {
        put_varint(&mut out, ((f.num as u64) << 3) | f.wire as u64);
        if f.wire == 2 { put_varint(&mut out, f.data.len() as u64); }
        out.extend_from_slice(&f.data);
    }
    out
}

fn varint_bytes(v: u64) -> Vec<u8> { let mut o = vec![]; put_varint(&mut o, v); o }
fn varint_val(d: &[u8]) -> Option<u64> { let mut p = 0; read_varint(d, &mut p) }

/// Fusion proto3 des occurrences répétées d'un champ message : la concaténation des charges utiles
/// équivaut à la fusion. Renvoie la charge fusionnée et la position de la première occurrence.
fn merged_message(fields: &[Field], num: u32) -> Option<(usize, Vec<u8>)> {
    let first = fields.iter().position(|f| f.num == num && f.wire == 2)?;
    let mut d = vec![];
    for f in fields.iter().filter(|f| f.num == num && f.wire == 2) { d.extend_from_slice(&f.data); }
    Some((first, d))
}

/// Valeur d'un champ à longueur (dernière occurrence).
fn last<'a>(fields: &'a [Field], num: u32) -> Option<&'a Field> { fields.iter().rev().find(|f| f.num == num) }

/// Charge utile du sous-message au chemin donné.
pub fn get_message(buf: &[u8], path: &[u32]) -> Option<Vec<u8>> {
    let mut cur = buf.to_vec();
    for &n in path {
        let f = parse(&cur)?;
        cur = merged_message(&f, n)?.1;
    }
    Some(cur)
}

/// Varint (enum, bool, uint) au chemin donné.
pub fn get_varint(buf: &[u8], path: &[u32]) -> Option<u64> {
    let (&n, parent) = path.split_last()?;
    let m = get_message(buf, parent)?;
    let f = parse(&m)?;
    let fl = last(&f, n)?;
    if fl.wire != 0 { return None; }
    varint_val(&fl.data)
}

/// Wrapper `BoolValue` / `UInt32Value` (message avec le champ 1) au chemin donné : `None` si absent.
pub fn get_wrapper(buf: &[u8], path: &[u32]) -> Option<u64> {
    let mut p = path.to_vec(); p.push(1);
    match get_message(buf, path) {
        Some(m) if m.is_empty() => Some(0), // wrapper présent mais valeur 0 (non sérialisée)
        Some(_) => get_varint(buf, &p).or(Some(0)),
        None => None,
    }
}

/// Identifiants d'un champ répétée `fixed64` (paquet ou occurrences isolées) au chemin donné ; vide si absent.
/// `None` si le tampon est illisible ou si le champ n'a pas le format attendu.
pub fn get_ids(buf: &[u8], path: &[u32]) -> Option<Vec<u64>> {
    let (&n, parent) = path.split_last()?;
    let Some(m) = (if parent.is_empty() { Some(buf.to_vec()) } else { get_message(buf, parent) }) else { return Some(vec![]) };
    let mut out = vec![];
    for f in parse(&m)?.iter().filter(|f| f.num == n) {
        match f.wire {
            2 => { if f.data.len() % 8 != 0 { return None; } for c in f.data.chunks_exact(8) { out.push(u64::from_le_bytes(c.try_into().ok()?)); } }
            1 => out.push(u64::from_le_bytes(f.data.as_slice().try_into().ok()?)),
            _ => return None,
        }
    }
    Some(out)
}

/// Édition d'une liste d'identifiants : (liste actuelle ∪ `ajouter`) \ `retirer`, l'ordre existant étant conservé.
/// Renvoie le nouveau tampon et le champ de premier niveau touché ; rien n'est modifié si la liste ne change pas.
pub fn editer_ids(buf: &[u8], path: &[u32], ajouter: &[u64], retirer: &[u64]) -> Option<(Vec<u8>, Vec<u32>)> {
    let cur = get_ids(buf, path)?;
    let mut neuf: Vec<u64> = cur.iter().copied().filter(|i| !retirer.contains(i)).collect();
    for a in ajouter { if !retirer.contains(a) && !neuf.contains(a) { neuf.push(*a); } }
    if neuf == cur { return Some((buf.to_vec(), vec![])); }
    let b = set(buf, path, &Value::Ids(neuf))?;
    Some((b, vec![*path.first()?]))
}

/// Texte (champ à longueur UTF-8) au chemin donné.
pub fn get_string(buf: &[u8], path: &[u32]) -> Option<String> {
    let (&n, parent) = path.split_last()?;
    let m = get_message(buf, parent)?;
    let f = parse(&m)?;
    let fl = last(&f, n)?;
    if fl.wire != 2 { return None; }
    String::from_utf8(fl.data.clone()).ok()
}

/// Valeur à écrire.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Varint direct (enum, bool, entier). 0 : champ retiré (proto3), conserve l'état « défaut ».
    Varint(u64),
    /// Wrapper `BoolValue`/`UInt32Value` : message présent contenant le champ 1 (présence explicite).
    Wrapper(u64),
    /// Texte direct.
    Str(String),
    /// Wrapper `StringValue` (message avec le champ 1 en texte).
    WrapperStr(String),
    /// Liste répétée de `fixed64` (identifiants), écrite en paquet ; liste vide = champ retiré.
    Ids(Vec<u64>),
    /// Retire le champ (et ses doublons).
    Remove,
}

fn leaf(num: u32, v: &Value) -> Option<Field> {
    Some(match v {
        Value::Varint(0) | Value::Remove => return None,
        Value::Varint(x) => Field { num, wire: 0, data: varint_bytes(*x) },
        Value::Wrapper(x) => {
            let inner = if *x == 0 { vec![] } else { encode(&[Field { num: 1, wire: 0, data: varint_bytes(*x) }]) };
            Field { num, wire: 2, data: inner }
        }
        Value::Str(s) => Field { num, wire: 2, data: s.as_bytes().to_vec() },
        Value::Ids(l) if l.is_empty() => return None,
        Value::Ids(l) => Field { num, wire: 2, data: l.iter().flat_map(|i| i.to_le_bytes()).collect() },
        Value::WrapperStr(s) => {
            let inner = if s.is_empty() { vec![] } else { encode(&[Field { num: 1, wire: 2, data: s.as_bytes().to_vec() }]) };
            Field { num, wire: 2, data: inner }
        }
    })
}

/// Écrit `v` au chemin donné en créant les messages intermédiaires ; tous les autres octets sont conservés.
/// `None` si le tampon (ou un message intermédiaire) est illisible : on refuse alors d'écrire.
pub fn set(buf: &[u8], path: &[u32], v: &Value) -> Option<Vec<u8>> {
    let (&n, rest) = path.split_first()?;
    let mut fields = parse(buf)?;
    if rest.is_empty() {
        let pos = fields.iter().position(|f| f.num == n);
        fields.retain(|f| f.num != n);
        if let Some(nf) = leaf(n, v) {
            let at = pos.map_or(fields.len(), |p| p.min(fields.len()));
            fields.insert(at, nf);
        }
        return Some(encode(&fields));
    }
    if matches!(v, Value::Remove) && merged_message(&fields, n).is_none() { return Some(buf.to_vec()); }
    // un champ de même numéro mais de type filaire différent : on ne touche à rien
    if fields.iter().any(|f| f.num == n && f.wire != 2) { return None; }
    let (pos, inner) = merged_message(&fields, n).unwrap_or((fields.len(), vec![]));
    let new_inner = set(&inner, rest, v)?;
    fields.retain(|f| f.num != n);
    fields.insert(pos.min(fields.len()), Field { num: n, wire: 2, data: new_inner });
    Some(encode(&fields))
}

/// Remplace dans `cur` les champs de premier niveau présents dans `upd` (fusion par champ de premier
/// niveau, comme `USER_SETTINGS_PROTO_UPDATE` avec `partial`). Les autres champs de `cur` sont intacts.
pub fn merge_top(cur: &[u8], upd: &[u8]) -> Option<Vec<u8>> {
    let mut c = parse(cur)?;
    let u = parse(upd)?;
    let nums: Vec<u32> = { let mut v: Vec<u32> = u.iter().map(|f| f.num).collect(); v.dedup(); v };
    for n in nums {
        let pos = c.iter().position(|f| f.num == n);
        c.retain(|f| f.num != n);
        let at = pos.map_or(c.len(), |p| p.min(c.len()));
        for (i, f) in u.iter().filter(|f| f.num == n).enumerate() { c.insert((at + i).min(c.len()), f.clone()); }
    }
    Some(encode(&c))
}

/// Message à envoyer en PATCH : uniquement les champs de premier niveau `tops`, pris tels quels dans
/// l'état complet `full` (sous-messages entiers, champs inconnus compris).
pub fn partial_patch(full: &[u8], tops: &[u32]) -> Option<Vec<u8>> {
    let f = parse(full)?;
    let sel: Vec<Field> = f.into_iter().filter(|x| tops.contains(&x.num)).collect();
    Some(encode(&sel))
}

/// Modifications d'un changement de statut : `status(11).status(1)` (StringValue) et, si demandé, le
/// texte du statut personnalisé (`custom_status(2).text(1)`) ; chaîne vide = statut personnalisé effacé.
/// Les autres sous-champs de `status` (ex. `show_current_game`) ne sont pas touchés.
pub fn statut_edits(status: &str, custom: Option<&str>) -> Vec<(Vec<u32>, Value)> {
    let mut e = vec![(vec![11, 1], Value::WrapperStr(status.to_string()))];
    match custom {
        Some("") => e.push((vec![11, 2], Value::Remove)),
        Some(t) => e.push((vec![11, 2, 1], Value::Str(t.to_string()))),
        None => {}
    }
    e
}

/// Applique des modifications : état complet modifié + champs de premier niveau touchés (à envoyer en PATCH).
pub fn appliquer(buf: &[u8], edits: &[(Vec<u32>, Value)]) -> Option<(Vec<u8>, Vec<u32>)> {
    let mut neuf = buf.to_vec();
    let mut tops = vec![];
    for (path, v) in edits {
        neuf = set(&neuf, path, v)?;
        let t = *path.first()?;
        if !tops.contains(&t) { tops.push(t); }
    }
    Some((neuf, tops))
}

// ---------------------------------------------------------------------------------------------
// Dossiers du rail : `PreloadedUserSettings.guild_folders` (champ 14, message `GuildFolders`)
//   GuildFolders { repeated GuildFolder folders = 1; (autres champs : conservés tels quels) }
//   GuildFolder  { repeated fixed64 guild_ids = 1; Int64Value id = 2; StringValue name = 3; UInt64Value color = 4; }
// Seuls les champs `folders` (1) du message 14 sont réécrits ; tout le reste (champs inconnus du
// message 14, des dossiers, du message de premier niveau) est recopié octet pour octet.
// ---------------------------------------------------------------------------------------------

/// Numéro du champ `guild_folders` dans `PreloadedUserSettings`.
pub const CHAMP_DOSSIERS: u32 = 14;

/// Un dossier du rail. `id` absent = serveur isolé (un dossier « implicite » à un seul serveur).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Dossier { pub id: Option<i64>, pub nom: Option<String>, pub couleur: Option<u64>, pub serveurs: Vec<u64> }

fn lire_dossier(d: &[u8]) -> Option<Dossier> {
    let mut o = Dossier::default();
    for f in parse(d)? {
        match (f.num, f.wire) {
            (1, 2) => { if f.data.len() % 8 != 0 { return None; } for ch in f.data.chunks_exact(8) { o.serveurs.push(u64::from_le_bytes(ch.try_into().ok()?)); } }
            (1, 1) => o.serveurs.push(u64::from_le_bytes(f.data.as_slice().try_into().ok()?)),
            (2, 2) => o.id = Some(get_varint(&f.data, &[1]).unwrap_or(0) as i64),
            (3, 2) => o.nom = get_string(&f.data, &[1]),
            (4, 2) => o.couleur = Some(get_varint(&f.data, &[1]).unwrap_or(0)),
            _ => {}
        }
    }
    Some(o)
}

/// Dossiers lus dans les octets des réglages (ordre du rail). `None` si le tampon est illisible.
pub fn lire_dossiers(buf: &[u8]) -> Option<Vec<Dossier>> {
    let top = parse(buf)?;
    let Some((_, gf)) = merged_message(&top, CHAMP_DOSSIERS) else { return Some(vec![]) };
    let mut out = vec![];
    for f in parse(&gf)? { if f.num == 1 && f.wire == 2 { out.push(lire_dossier(&f.data)?); } }
    Some(out)
}

/// Octets d'un dossier : on part des octets d'origine s'il y en a (champs inconnus conservés), sinon à neuf.
fn ecrire_dossier(d: &Dossier, origine: Option<&[u8]>) -> Option<Vec<u8>> {
    let mut b = origine.map(|o| o.to_vec()).unwrap_or_default();
    parse(&b)?;
    b = match d.id { Some(i) => set(&b, &[2], &Value::Wrapper(i as u64))?, None => set(&b, &[2], &Value::Remove)? };
    b = match d.nom.as_deref().filter(|n| !n.is_empty()) { Some(n) => set(&b, &[3], &Value::WrapperStr(n.to_string()))?, None => set(&b, &[3], &Value::Remove)? };
    b = match d.couleur { Some(c) => set(&b, &[4], &Value::Wrapper(c))?, None => set(&b, &[4], &Value::Remove)? };
    // identifiants : un seul champ « paquet » (proto3), à la place du premier champ 1
    let mut champs = parse(&b)?;
    let paquet = Field { num: 1, wire: 2, data: d.serveurs.iter().flat_map(|g| g.to_le_bytes()).collect() };
    let pos = champs.iter().position(|f| f.num == 1);
    champs.retain(|f| f.num != 1);
    if !d.serveurs.is_empty() { champs.insert(pos.unwrap_or(0).min(champs.len()), paquet); }
    Some(encode(&champs))
}

/// Vrai si les deux messages ont exactement les mêmes champs de premier niveau, dans le même ordre,
/// sauf ceux de numéro `num`.
pub fn identique_hors_champ(a: &[u8], b: &[u8], num: u32) -> bool {
    match (parse(a), parse(b)) {
        (Some(x), Some(y)) => {
            let fx: Vec<&Field> = x.iter().filter(|f| f.num != num).collect();
            let fy: Vec<&Field> = y.iter().filter(|f| f.num != num).collect();
            fx == fy
        }
        _ => false,
    }
}

/// Remplace la liste des dossiers par `neuf` en conservant tout le reste des réglages octet pour octet.
/// - un dossier inchangé (même id, nom, couleur, serveurs) garde exactement ses octets d'origine ;
/// - un dossier modifié garde ses champs inconnus ;
/// - les serveurs que `connu` ne reconnaît pas (absents de la liste locale) ne sont jamais perdus : ils
///   restent dans leur dossier d'origine (ou dans un dossier à part si ce dossier a disparu).
/// `None` si le tampon est illisible : l'appelant n'écrit alors rien.
pub fn ecrire_dossiers(buf: &[u8], neuf: &[Dossier], connu: &dyn Fn(u64) -> bool) -> Option<Vec<u8>> {
    let mut top = parse(buf)?;
    if top.iter().any(|f| f.num == CHAMP_DOSSIERS && f.wire != 2) { return None; }
    let (pos14, gf) = merged_message(&top, CHAMP_DOSSIERS).unwrap_or((usize::MAX, vec![]));
    let mut gf_champs = parse(&gf)?;
    // dossiers d'origine : (octets, décodé)
    let mut anciens: Vec<(Vec<u8>, Dossier)> = vec![];
    for f in &gf_champs { if f.num == 1 && f.wire == 2 { anciens.push((f.data.clone(), lire_dossier(&f.data)?)); } }
    let mut pris = vec![false; anciens.len()];
    let mut sortie: Vec<Vec<u8>> = vec![];
    for d in neuf {
        let m = anciens.iter().enumerate().position(|(i, (_, a))| !pris[i] && match d.id { Some(_) => a.id == d.id, None => a.id.is_none() && a.serveurs.len() == 1 && d.serveurs.len() == 1 && a.serveurs == d.serveurs });
        let mut d = d.clone();
        if let Some(i) = m {
            pris[i] = true;
            // serveurs inconnus de l'ancien dossier : conservés
            for g in &anciens[i].1.serveurs { if !connu(*g) && !neuf.iter().any(|x| x.serveurs.contains(g)) && !d.serveurs.contains(g) { d.serveurs.push(*g); } }
            if anciens[i].1 == d { sortie.push(anciens[i].0.clone()); } else { sortie.push(ecrire_dossier(&d, Some(&anciens[i].0))?); }
        } else { sortie.push(ecrire_dossier(&d, None)?); }
    }
    // anciens dossiers non repris : on ne garde que leurs serveurs inconnus
    for (i, (o, a)) in anciens.iter().enumerate() {
        if pris[i] { continue; }
        let orphelins: Vec<u64> = a.serveurs.iter().copied().filter(|g| !connu(*g) && !neuf.iter().any(|x| x.serveurs.contains(g))).collect();
        if orphelins.is_empty() { continue; }
        if orphelins.len() == a.serveurs.len() { sortie.push(o.clone()); }
        else { sortie.push(ecrire_dossier(&Dossier { serveurs: orphelins, ..a.clone() }, Some(o))?); }
    }
    // reconstruit le message 14 : les dossiers prennent la place du premier champ 1, le reste est inchangé
    let p1 = gf_champs.iter().position(|f| f.num == 1);
    gf_champs.retain(|f| f.num != 1);
    let at = p1.unwrap_or(gf_champs.len()).min(gf_champs.len());
    for (k, d) in sortie.into_iter().enumerate() { gf_champs.insert(at + k, Field { num: 1, wire: 2, data: d }); }
    let nouveau = Field { num: CHAMP_DOSSIERS, wire: 2, data: encode(&gf_champs) };
    let place = if pos14 == usize::MAX { top.iter().position(|f| f.num > CHAMP_DOSSIERS).unwrap_or(top.len()) } else { pos14.min(top.len()) };
    top.retain(|f| f.num != CHAMP_DOSSIERS);
    top.insert(place.min(top.len()), nouveau);
    Some(encode(&top))
}

// ---------------------------------------------------------------------------------------------
// Favoris : `PreloadedUserSettings.favorites` (champ 15, message `Favorites`) — numéros VÉRIFIÉS dans
// schéma protobuf des réglages utilisateur (user_settings) :
//   Favorites       { map<fixed64, FavoriteChannel> favorite_channels = 1; bool muted = 2; … champs 3 à 8 }
//   (entrée de map) { fixed64 key = 1; FavoriteChannel value = 2; }
//   FavoriteChannel { string nickname = 1; FavoriteChannelType type = 2 (1 salon, 2 catégorie);
//                     uint32 position = 3; fixed64 parent_id = 4; UInt32Value channel_type = 5; bool collapsed = 6 }
// Seules les entrées de la map (champ 1 du message 15) sont réécrites ; tout le reste (muted, champs 3 à 8,
// champs inconnus du message 15, des entrées et des valeurs, du message de premier niveau) est recopié
// octet pour octet, et une entrée inchangée garde exactement ses octets d'origine.
// ---------------------------------------------------------------------------------------------

/// Numéro du champ `favorites` dans `PreloadedUserSettings` (vérifié).
pub const CHAMP_FAVORIS: u32 = 15;
/// `FavoriteChannelType` : salon ou MP référencé / catégorie.
pub const FAV_SALON: u64 = 1;
pub const FAV_CATEGORIE: u64 = 2;

/// Une entrée de favoris : salon (ou MP) référencé, ou catégorie. `id` = clé de la map (identifiant du
/// salon, ou de la catégorie) ; `parent` = identifiant de la catégorie (0 : hors catégorie).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Favori { pub id: u64, pub surnom: String, pub genre: u64, pub position: u32, pub parent: u64, pub replie: bool }

fn fixed64(d: &[u8]) -> Option<u64> { Some(u64::from_le_bytes(d.try_into().ok()?)) }

/// Décode la valeur (`FavoriteChannel`) d'une entrée. `None` si un champ connu a un mauvais type filaire.
fn lire_valeur(id: u64, v: &[u8]) -> Option<Favori> {
    let mut o = Favori { id, ..Default::default() };
    for f in parse(v)? {
        match (f.num, f.wire) {
            (1, 2) => o.surnom = String::from_utf8(f.data).ok()?,
            (2, 0) => o.genre = varint_val(&f.data)?,
            (3, 0) => o.position = varint_val(&f.data)? as u32,
            (4, 1) => o.parent = fixed64(&f.data)?,
            (6, 0) => o.replie = varint_val(&f.data)? != 0,
            (1..=4, _) | (6, _) => return None,
            _ => {}
        }
    }
    Some(o)
}

/// Décode une entrée de map : clé (champ 1, fixed64) et valeur (champ 2, fusion proto3 des occurrences).
fn lire_entree(e: &[u8]) -> Option<Favori> {
    let champs = parse(e)?;
    let mut cle = None;
    for f in &champs {
        match (f.num, f.wire) { (1, 1) => cle = Some(fixed64(&f.data)?), (1, _) | (2, 0 | 1 | 5) => return None, _ => {} }
    }
    let valeur = merged_message(&champs, 2).map(|x| x.1).unwrap_or_default();
    lire_valeur(cle?, &valeur)
}

/// Entrées de la map telles que lues : (clé, octets de la dernière occurrence, décodé), dans l'ordre de première apparition.
fn entrees_brutes(buf: &[u8]) -> Option<Vec<(Vec<u8>, Favori)>> {
    let top = parse(buf)?;
    let Some((_, fav)) = merged_message(&top, CHAMP_FAVORIS) else { return Some(vec![]) };
    let mut out: Vec<(Vec<u8>, Favori)> = vec![];
    for f in parse(&fav)? {
        if f.num != 1 { continue; }
        if f.wire != 2 { return None; }
        let d = lire_entree(&f.data)?;
        // clé répétée : la dernière valeur l'emporte (proto3), à la place de la première apparition
        match out.iter().position(|(_, x)| x.id == d.id) { Some(i) => out[i] = (f.data, d), None => out.push((f.data, d)) }
    }
    Some(out)
}

/// Favoris lus dans les octets des réglages (ordre du tampon). `None` si le tampon est illisible.
pub fn lire_favoris(buf: &[u8]) -> Option<Vec<Favori>> { Some(entrees_brutes(buf)?.into_iter().map(|x| x.1).collect()) }

/// Remplace (ou retire si `nouveau` est `None`) le champ `num` : même place qu'avant, sinon dans l'ordre des numéros.
fn poser_champ(champs: &mut Vec<Field>, num: u32, nouveau: Option<Field>) {
    let pos = champs.iter().position(|f| f.num == num);
    champs.retain(|f| f.num != num);
    if let Some(n) = nouveau {
        let at = pos.unwrap_or_else(|| champs.iter().position(|f| f.num > num).unwrap_or(champs.len()));
        champs.insert(at.min(champs.len()), n);
    }
}

/// Octets de la valeur : champs inconnus conservés, un champ connu n'est réécrit que si sa valeur change.
fn ecrire_valeur(f: &Favori, origine: &[u8]) -> Option<Vec<u8>> {
    let actuel = lire_valeur(f.id, origine)?;
    let mut champs = parse(origine)?;
    let var = |n: u32, v: u64| Field { num: n, wire: 0, data: varint_bytes(v) };
    if actuel.surnom != f.surnom { poser_champ(&mut champs, 1, (!f.surnom.is_empty()).then(|| Field { num: 1, wire: 2, data: f.surnom.as_bytes().to_vec() })); }
    if actuel.genre != f.genre { poser_champ(&mut champs, 2, (f.genre != 0).then(|| var(2, f.genre))); }
    if actuel.position != f.position { poser_champ(&mut champs, 3, (f.position != 0).then(|| var(3, f.position as u64))); }
    if actuel.parent != f.parent { poser_champ(&mut champs, 4, (f.parent != 0).then(|| Field { num: 4, wire: 1, data: f.parent.to_le_bytes().to_vec() })); }
    if actuel.replie != f.replie { poser_champ(&mut champs, 6, f.replie.then(|| var(6, 1))); }
    Some(encode(&champs))
}

/// Octets d'une entrée de map : clé et valeur, champs inconnus de l'entrée conservés si on part d'une entrée existante.
fn ecrire_entree(f: &Favori, origine: Option<&[u8]>) -> Option<Vec<u8>> {
    let mut champs = match origine { Some(o) => parse(o)?, None => vec![] };
    let valeur_orig = merged_message(&champs, 2).map(|x| x.1).unwrap_or_default();
    let valeur = ecrire_valeur(f, &valeur_orig)?;
    if champs.iter().any(|x| x.num == 2 && x.wire != 2) { return None; }
    // clé inchangée : octets conservés ; valeur inchangée (fusion comprise) : champ 2 conservé tel quel
    if !champs.iter().any(|x| x.num == 1 && x.wire == 1 && fixed64(&x.data) == Some(f.id)) { poser_champ(&mut champs, 1, Some(Field { num: 1, wire: 1, data: f.id.to_le_bytes().to_vec() })); }
    if valeur != valeur_orig || champs.iter().filter(|x| x.num == 2).count() != 1 { poser_champ(&mut champs, 2, Some(Field { num: 2, wire: 2, data: valeur })); }
    Some(encode(&champs))
}

/// Remplace la liste des favoris par `neuf` en conservant tout le reste des réglages octet pour octet.
/// - liste identique à celle lue : le tampon est rendu tel quel ;
/// - une entrée inchangée garde exactement ses octets d'origine ; une entrée modifiée garde ses champs inconnus ;
/// - une entrée absente de `neuf` est retirée (action explicite de l'utilisateur) : l'appelant doit donc passer
///   la liste COMPLÈTE lue (y compris les salons qu'il ne sait pas afficher).
/// `None` si le tampon est illisible ou le champ 15 de mauvais type : l'appelant n'écrit alors rien.
pub fn ecrire_favoris(buf: &[u8], neuf: &[Favori]) -> Option<Vec<u8>> {
    let mut top = parse(buf)?;
    if top.iter().any(|f| f.num == CHAMP_FAVORIS && f.wire != 2) { return None; }
    let anciens = entrees_brutes(buf)?;
    if anciens.len() == neuf.len() && anciens.iter().zip(neuf).all(|((_, a), n)| a == n) { return Some(buf.to_vec()); }
    let (pos15, fav) = merged_message(&top, CHAMP_FAVORIS).unwrap_or((usize::MAX, vec![]));
    let mut fav_champs = parse(&fav)?;
    let mut sortie: Vec<Vec<u8>> = vec![];
    let mut vus: Vec<u64> = vec![];
    for n in neuf {
        if vus.contains(&n.id) { continue; }
        vus.push(n.id);
        sortie.push(match anciens.iter().find(|(_, a)| a.id == n.id) {
            Some((o, a)) if a == n => o.clone(),
            Some((o, _)) => ecrire_entree(n, Some(o))?,
            None => ecrire_entree(n, None)?,
        });
    }
    // les entrées prennent la place de la première entrée d'origine ; le reste du message 15 est inchangé
    let p1 = fav_champs.iter().position(|f| f.num == 1);
    fav_champs.retain(|f| f.num != 1);
    let at = p1.unwrap_or(fav_champs.len()).min(fav_champs.len());
    for (k, d) in sortie.into_iter().enumerate() { fav_champs.insert(at + k, Field { num: 1, wire: 2, data: d }); }
    // rien à créer si le compte n'a pas de favoris et n'en veut pas
    if pos15 == usize::MAX && !fav_champs.iter().any(|f| f.num == 1) { return Some(buf.to_vec()); }
    let nouveau = Field { num: CHAMP_FAVORIS, wire: 2, data: encode(&fav_champs) };
    let place = if pos15 == usize::MAX { top.iter().position(|f| f.num > CHAMP_FAVORIS).unwrap_or(top.len()) } else { pos15.min(top.len()) };
    top.retain(|f| f.num != CHAMP_FAVORIS);
    top.insert(place.min(top.len()), nouveau);
    Some(encode(&top))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Message de test : privacy(8){ champ inconnu 99 = 7, dm... } etc. avec des champs inconnus à tous les niveaux.
    fn exemple() -> Vec<u8> {
        let privacy = encode(&[
            Field { num: 3, wire: 2, data: vec![1, 2, 3, 4, 5, 6, 7, 8] },            // restricted_guild_ids (packé)
            Field { num: 32, wire: 0, data: varint_bytes(2) },                          // profile_visibility
            Field { num: 99, wire: 5, data: vec![9, 8, 7, 6] },                          // inconnu fixed32
            Field { num: 100, wire: 1, data: vec![1, 1, 1, 1, 1, 1, 1, 1] },             // inconnu fixed64
        ]);
        let status = encode(&[
            Field { num: 1, wire: 2, data: encode(&[Field { num: 1, wire: 2, data: b"idle".to_vec() }]) },
            Field { num: 3, wire: 2, data: vec![] },                                     // show_current_game = false (wrapper vide)
            Field { num: 77, wire: 0, data: varint_bytes(300) },                         // inconnu varint
        ]);
        encode(&[
            Field { num: 8, wire: 2, data: privacy },
            Field { num: 11, wire: 2, data: status },
            Field { num: 500, wire: 2, data: b"inconnu".to_vec() },
            Field { num: 6, wire: 2, data: encode(&[Field { num: 27, wire: 0, data: varint_bytes(3) }]) },
        ])
    }

    #[test]
    fn aller_retour_octet_pour_octet() {
        let b = exemple();
        assert_eq!(encode(&parse(&b).unwrap()), b);
        // varint non canonique (0x80 0x00 = 0) conservé tel quel
        let nc = vec![0x08, 0x80, 0x00];
        assert_eq!(encode(&parse(&nc).unwrap()), nc);
        assert!(parse(&[0x0b]).is_none(), "groupe refusé");
        assert!(parse(&[0x12, 0x05, 0x01]).is_none(), "longueur trop grande");
    }

    #[test]
    fn modifier_un_enum_de_privacy_sans_toucher_le_reste() {
        let b = exemple();
        assert_eq!(get_varint(&b, &[8, 32]), Some(2));
        let n = set(&b, &[8, 32], &Value::Varint(3)).unwrap();
        assert_eq!(get_varint(&n, &[8, 32]), Some(3));
        // tout le reste est identique : on ne diffère que de la valeur de l'enum
        let (pa, pb) = (parse(&b).unwrap(), parse(&n).unwrap());
        assert_eq!(pa.len(), pb.len());
        for (x, y) in pa.iter().zip(&pb) { if x.num != 8 { assert_eq!(x, y); } }
        let (ia, ib) = (parse(&get_message(&b, &[8]).unwrap()).unwrap(), parse(&get_message(&n, &[8]).unwrap()).unwrap());
        for (x, y) in ia.iter().zip(&ib) { if x.num != 32 { assert_eq!(x, y); } else { assert_eq!(y.data, vec![3]); } }
        // revenir à la valeur d'origine redonne les octets d'origine
        assert_eq!(set(&n, &[8, 32], &Value::Varint(2)).unwrap(), b);
    }

    #[test]
    fn wrappers_et_creation() {
        let b = exemple();
        assert_eq!(get_wrapper(&b, &[11, 3]), Some(0));
        assert_eq!(get_wrapper(&b, &[8, 29]), None);
        let n = set(&b, &[8, 30], &Value::Wrapper(1)).unwrap();
        assert_eq!(get_wrapper(&n, &[8, 30]), Some(1));
        assert_eq!(get_varint(&n, &[8, 32]), Some(2));
        let n = set(&n, &[8, 30], &Value::Wrapper(0)).unwrap();
        assert_eq!(get_wrapper(&n, &[8, 30]), Some(0), "présence explicite d'un false");
        // création d'un sous-message absent
        let v = set(&[], &[7, 2, 1], &Value::Varint(5)).unwrap();
        assert_eq!(get_varint(&v, &[7, 2, 1]), Some(5));
    }

    #[test]
    fn fusion_partielle_et_patch() {
        let b = exemple();
        let upd = encode(&[Field { num: 11, wire: 2, data: vec![] }]);
        let m = merge_top(&b, &upd).unwrap();
        assert_eq!(get_message(&m, &[11]).unwrap(), Vec::<u8>::new());
        assert_eq!(get_message(&m, &[8]), get_message(&b, &[8]));
        assert_eq!(get_message(&m, &[500]), get_message(&b, &[500]));
        // le PATCH ne contient que le champ de premier niveau demandé, en entier
        let p = partial_patch(&b, &[8]).unwrap();
        let f = parse(&p).unwrap();
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].data, get_message(&b, &[8]).unwrap());
    }

    /// Régression : l'ancien SetStatus n'envoyait que status/custom_status et effaçait le reste (show_current_game…).
    #[test]
    fn changement_de_statut_conserve_le_reste() {
        let b = exemple();
        let (n, tops) = appliquer(&b, &statut_edits("dnd", Some("En réunion"))).unwrap();
        assert_eq!(tops, vec![11]);
        assert_eq!(get_string(&n, &[11, 1, 1]).as_deref(), Some("dnd"));
        assert_eq!(get_string(&n, &[11, 2, 1]).as_deref(), Some("En réunion"));
        assert_eq!(get_wrapper(&n, &[11, 3]), Some(0), "show_current_game conservé (présent, false)");
        assert_eq!(get_varint(&n, &[11, 77]), Some(300), "champ inconnu conservé");
        // hors de `status`, tout est identique octet pour octet
        for num in [8u32, 6, 500] { assert_eq!(get_message(&n, &[num]), get_message(&b, &[num])); }
        // le PATCH n'embarque que le champ 11, en entier (sous-champs conservés compris)
        let patch = parse(&partial_patch(&n, &tops).unwrap()).unwrap();
        assert_eq!(patch.len(), 1);
        assert_eq!(get_varint(&encode(&patch), &[11, 77]), Some(300));
        assert_eq!(get_wrapper(&encode(&patch), &[11, 3]), Some(0));
        // effacer le statut personnalisé ne retire que lui
        let (m, _) = appliquer(&n, &statut_edits("online", Some(""))).unwrap();
        assert_eq!(get_message(&m, &[11, 2]), None);
        assert_eq!(get_varint(&m, &[11, 77]), Some(300));
        // statut seul : le statut personnalisé existant n'est pas touché
        let (k, _) = appliquer(&n, &statut_edits("idle", None)).unwrap();
        assert_eq!(get_string(&k, &[11, 2, 1]).as_deref(), Some("En réunion"));
    }

    // ---- dossiers du rail ----
    fn dossier_brut(ids: &[u64], id: Option<i64>, nom: Option<&str>, couleur: Option<u64>, inconnu: bool) -> Vec<u8> {
        let mut f = vec![Field { num: 1, wire: 2, data: ids.iter().flat_map(|g| g.to_le_bytes()).collect() }];
        if let Some(i) = id { f.push(Field { num: 2, wire: 2, data: encode(&[Field { num: 1, wire: 0, data: varint_bytes(i as u64) }]) }); }
        if let Some(n) = nom { f.push(Field { num: 3, wire: 2, data: encode(&[Field { num: 1, wire: 2, data: n.as_bytes().to_vec() }]) }); }
        if let Some(c) = couleur { f.push(Field { num: 4, wire: 2, data: encode(&[Field { num: 1, wire: 0, data: varint_bytes(c) }]) }); }
        if inconnu { f.push(Field { num: 40, wire: 0, data: varint_bytes(9) }); }
        encode(&f)
    }
    /// Réglages d'essai : champs inconnus partout, dossiers variés (dont un id > 2^53, un id négatif, un serveur inconnu).
    fn reglages_dossiers() -> Vec<u8> {
        let gf = encode(&[
            Field { num: 1, wire: 2, data: dossier_brut(&[111], None, None, None, false) },
            Field { num: 1, wire: 2, data: dossier_brut(&[1, 2, 3], Some(1_700_000_000_123), Some("Jeux"), Some(0x5865f2), true) },
            Field { num: 1, wire: 2, data: dossier_brut(&[4, 999], Some(-5), None, None, false) },
            Field { num: 2, wire: 2, data: vec![1, 2, 3, 4, 5, 6, 7, 8] }, // champ voisin du message 14 (inconnu de nous)
        ]);
        let mut b = exemple();
        let f = parse(&b).unwrap();
        // insère le champ 14 entre les champs existants (après le champ 11, avant 500)
        let mut v = vec![];
        for x in f { if x.num == 500 { v.push(Field { num: 14, wire: 2, data: gf.clone() }); } v.push(x); }
        b = encode(&v);
        b
    }
    fn connu_sauf_999(g: u64) -> bool { g != 999 }

    #[test]
    fn dossiers_lecture() {
        let d = lire_dossiers(&reglages_dossiers()).unwrap();
        assert_eq!(d.len(), 3);
        assert_eq!(d[0], Dossier { id: None, nom: None, couleur: None, serveurs: vec![111] });
        assert_eq!(d[1], Dossier { id: Some(1_700_000_000_123), nom: Some("Jeux".into()), couleur: Some(0x5865f2), serveurs: vec![1, 2, 3] });
        assert_eq!(d[2].id, Some(-5));
        assert_eq!(lire_dossiers(&exemple()).unwrap(), vec![]);
    }

    #[test]
    fn dossiers_aller_retour_sans_modification_identique_octet_pour_octet() {
        let b = reglages_dossiers();
        let d = lire_dossiers(&b).unwrap();
        // la couche « connus » ignore 999 : il ne figure pas dans la liste locale mais doit rester
        let local: Vec<Dossier> = d.iter().cloned().map(|mut x| { x.serveurs.retain(|g| *g != 999); x }).collect();
        assert_eq!(ecrire_dossiers(&b, &local, &connu_sauf_999).unwrap(), b);
        assert_eq!(ecrire_dossiers(&b, &d, &|_| true).unwrap(), b);
        // plusieurs passes : stable
        let b2 = ecrire_dossiers(&b, &local, &connu_sauf_999).unwrap();
        assert_eq!(ecrire_dossiers(&b2, &local, &connu_sauf_999).unwrap(), b);
    }

    #[test]
    fn dossiers_reordonner_ne_change_que_le_message_14() {
        let b = reglages_dossiers();
        let mut d = lire_dossiers(&b).unwrap();
        d[2].serveurs.retain(|g| *g != 999);
        d.reverse();
        let n = ecrire_dossiers(&b, &d, &connu_sauf_999).unwrap();
        // tous les autres champs de premier niveau sont identiques, à la même place
        let (pa, pb) = (parse(&b).unwrap(), parse(&n).unwrap());
        assert_eq!(pa.len(), pb.len());
        for (x, y) in pa.iter().zip(&pb) { if x.num != 14 { assert_eq!(x, y); } else { assert_eq!(y.num, 14); assert_ne!(x.data, y.data); } }
        // le champ voisin du message 14 est conservé, les dossiers sont dans le nouvel ordre
        let gf = parse(&get_message(&n, &[14]).unwrap()).unwrap();
        assert!(gf.iter().any(|f| f.num == 2 && f.data == vec![1, 2, 3, 4, 5, 6, 7, 8]));
        let l = lire_dossiers(&n).unwrap();
        assert_eq!(l.iter().map(|x| x.id).collect::<Vec<_>>(), vec![Some(-5), Some(1_700_000_000_123), None]);
        // le serveur inconnu (999) est toujours là
        assert!(l[0].serveurs.contains(&999));
        // les dossiers non modifiés gardent leurs octets (dont le champ inconnu 40 du dossier « Jeux »)
        assert!(gf.iter().any(|f| f.num == 1 && get_varint(&f.data, &[40]) == Some(9)));
        assert!(identique_hors_champ(&b, &n, 14));
        // et le PATCH n'embarque que le champ 14
        let p = parse(&partial_patch(&n, &[14]).unwrap()).unwrap();
        assert_eq!(p.len(), 1); assert_eq!(p[0].num, 14);
    }

    #[test]
    fn dossiers_retour_a_l_ordre_initial() {
        let b = reglages_dossiers();
        let d = lire_dossiers(&b).unwrap();
        let mut local: Vec<Dossier> = d.iter().cloned().map(|mut x| { x.serveurs.retain(|g| *g != 999); x }).collect();
        local.swap(0, 2);
        let n = ecrire_dossiers(&b, &local, &connu_sauf_999).unwrap();
        assert_ne!(n, b);
        local.swap(0, 2);
        assert_eq!(ecrire_dossiers(&n, &local, &connu_sauf_999).unwrap(), b, "ordre rétabli = octets d'origine");
    }

    #[test]
    fn dossiers_creation_nom_couleur_et_champs_inconnus() {
        let b = reglages_dossiers();
        let mut local: Vec<Dossier> = lire_dossiers(&b).unwrap().into_iter().map(|mut x| { x.serveurs.retain(|g| *g != 999); x }).collect();
        // renommer + recolorer « Jeux » : son champ inconnu 40 est conservé
        local[1].nom = Some("Amis".into()); local[1].couleur = Some(0xed4245);
        // nouveau dossier à partir de deux serveurs
        local.push(Dossier { id: Some(77), nom: None, couleur: None, serveurs: vec![5, 6] });
        let n = ecrire_dossiers(&b, &local, &connu_sauf_999).unwrap();
        let l = lire_dossiers(&n).unwrap();
        assert_eq!(l[1].nom.as_deref(), Some("Amis")); assert_eq!(l[1].couleur, Some(0xed4245));
        assert_eq!(l[3], Dossier { id: Some(77), nom: None, couleur: None, serveurs: vec![5, 6] });
        let gf = parse(&get_message(&n, &[14]).unwrap()).unwrap();
        assert!(gf.iter().any(|f| f.num == 1 && get_varint(&f.data, &[40]) == Some(9)));
        assert!(l[2].serveurs.contains(&999));
        // hors du champ 14 : rien ne bouge
        for num in [6u32, 8, 11, 500] { assert_eq!(get_message(&n, &[num]), get_message(&b, &[num])); }
        // sans couleur ni nom : champs retirés
        local[1].nom = None; local[1].couleur = None;
        let n2 = ecrire_dossiers(&n, &local, &connu_sauf_999).unwrap();
        let l2 = lire_dossiers(&n2).unwrap();
        assert_eq!((l2[1].nom.clone(), l2[1].couleur), (None, None));
    }

    #[test]
    fn dossiers_depuis_zero_et_cas_limites() {
        // compte sans aucun dossier : le champ 14 est créé à sa place canonique, le reste est intact
        let b = exemple();
        let d = vec![Dossier { id: None, nom: None, couleur: None, serveurs: vec![10] }, Dossier { id: Some(5), nom: Some("X".into()), couleur: None, serveurs: vec![11, 12] }];
        let n = ecrire_dossiers(&b, &d, &|_| true).unwrap();
        assert_eq!(lire_dossiers(&n).unwrap(), d);
        let nums: Vec<u32> = parse(&n).unwrap().iter().map(|f| f.num).collect();
        assert_eq!(nums, vec![8, 11, 14, 500, 6]);
        for num in [6u32, 8, 11, 500] { assert_eq!(get_message(&n, &[num]), get_message(&b, &[num])); }
        // tampon illisible ou champ 14 de mauvais type : refus
        assert!(ecrire_dossiers(&[0x0b], &d, &|_| true).is_none());
        assert!(ecrire_dossiers(&[0x70, 0x01], &d, &|_| true).is_none());
        // dossier supprimé : son serveur connu disparaît, mais un serveur inconnu est conservé à part
        let b = reglages_dossiers();
        let n = ecrire_dossiers(&b, &[], &connu_sauf_999).unwrap();
        let l = lire_dossiers(&n).unwrap();
        assert_eq!(l.len(), 1); assert_eq!(l[0].serveurs, vec![999]); assert_eq!(l[0].id, Some(-5));
        // dossier à id négatif et énorme : aller-retour exact
        let g = vec![Dossier { id: Some(i64::MIN + 3), nom: None, couleur: Some(u32::MAX as u64), serveurs: vec![u64::MAX, 0, 1 << 60] }];
        assert_eq!(lire_dossiers(&ecrire_dossiers(&[], &g, &|_| true).unwrap()).unwrap(), g);
    }

    #[test]
    fn dossiers_non_empaquetes_et_champ_repete() {
        // ids non empaquetés (fixed64 un par un) et message 14 en deux morceaux : lus correctement
        let un = encode(&[Field { num: 1, wire: 1, data: 7u64.to_le_bytes().to_vec() }, Field { num: 1, wire: 1, data: 8u64.to_le_bytes().to_vec() }]);
        let a = encode(&[Field { num: 1, wire: 2, data: un }]);
        let b = encode(&[Field { num: 1, wire: 2, data: dossier_brut(&[9], None, None, None, false) }]);
        let buf = encode(&[Field { num: 14, wire: 2, data: a }, Field { num: 3, wire: 0, data: vec![1] }, Field { num: 14, wire: 2, data: b }]);
        let l = lire_dossiers(&buf).unwrap();
        assert_eq!(l.iter().map(|x| x.serveurs.clone()).collect::<Vec<_>>(), vec![vec![7, 8], vec![9]]);
        // réécriture identique : mêmes dossiers, champ 3 intact
        let n = ecrire_dossiers(&buf, &l, &|_| true).unwrap();
        assert_eq!(lire_dossiers(&n).unwrap(), l);
        assert_eq!(get_varint(&n, &[3]), Some(1));
    }

    // ---- favoris ----
    fn val_brute(surnom: &str, genre: u64, pos: u32, parent: u64, replie: bool, inconnu: bool) -> Vec<u8> {
        let mut f = vec![];
        if !surnom.is_empty() { f.push(Field { num: 1, wire: 2, data: surnom.as_bytes().to_vec() }); }
        if genre != 0 { f.push(Field { num: 2, wire: 0, data: varint_bytes(genre) }); }
        if pos != 0 { f.push(Field { num: 3, wire: 0, data: varint_bytes(pos as u64) }); }
        if parent != 0 { f.push(Field { num: 4, wire: 1, data: parent.to_le_bytes().to_vec() }); }
        f.push(Field { num: 5, wire: 2, data: encode(&[Field { num: 1, wire: 0, data: varint_bytes(0) }]) }); // channel_type (wrapper)
        if replie { f.push(Field { num: 6, wire: 0, data: varint_bytes(1) }); }
        if inconnu { f.push(Field { num: 40, wire: 0, data: varint_bytes(9) }); }
        encode(&f)
    }
    fn entree_brute(id: u64, valeur: Vec<u8>, inconnu: bool) -> Field {
        let mut f = vec![Field { num: 1, wire: 1, data: id.to_le_bytes().to_vec() }, Field { num: 2, wire: 2, data: valeur }];
        if inconnu { f.push(Field { num: 77, wire: 0, data: varint_bytes(5) }); }
        Field { num: 1, wire: 2, data: encode(&f) }
    }
    const CAT: u64 = (1 << 60) + 7; // identifiant > 2^53
    /// Réglages d'essai : champs inconnus partout, favoris variés (salon hors catégorie, catégorie repliée, salons dedans,
    /// identifiant > 2^53), champs voisins dans le message 15 (muted, guild_visible, inconnu).
    fn reglages_favoris() -> Vec<u8> {
        let fav = encode(&[
            entree_brute(100, val_brute("", FAV_SALON, 1, 0, false, false), false),
            entree_brute(CAT, val_brute("Projets", FAV_CATEGORIE, 2, 0, true, true), true),
            Field { num: 2, wire: 0, data: varint_bytes(1) },                                           // muted = true
            entree_brute(200, val_brute("", FAV_SALON, 1, CAT, false, true), false),
            entree_brute(201, val_brute("", FAV_SALON, 2, CAT, false, false), false),
            Field { num: 3, wire: 2, data: encode(&[Field { num: 1, wire: 0, data: varint_bytes(1) }]) }, // guild_visible
            Field { num: 90, wire: 5, data: vec![1, 2, 3, 4] },                                          // inconnu du message 15
        ]);
        let mut v = vec![];
        for x in parse(&exemple()).unwrap() { if x.num == 500 { v.push(Field { num: 15, wire: 2, data: fav.clone() }); } v.push(x); }
        encode(&v)
    }

    #[test]
    fn favoris_lecture() {
        let l = lire_favoris(&reglages_favoris()).unwrap();
        assert_eq!(l.len(), 4);
        assert_eq!(l[0], Favori { id: 100, surnom: "".into(), genre: FAV_SALON, position: 1, parent: 0, replie: false });
        assert_eq!(l[1], Favori { id: CAT, surnom: "Projets".into(), genre: FAV_CATEGORIE, position: 2, parent: 0, replie: true });
        assert_eq!((l[2].id, l[2].parent, l[2].position), (200, CAT, 1));
        assert_eq!(lire_favoris(&exemple()).unwrap(), vec![]);
        assert!(lire_favoris(&[0x0b]).is_none());
    }

    #[test]
    fn favoris_aller_retour_sans_modification_identique_octet_pour_octet() {
        let b = reglages_favoris();
        let l = lire_favoris(&b).unwrap();
        assert_eq!(ecrire_favoris(&b, &l).unwrap(), b);
        // sans favoris du tout et sans en vouloir : aucun champ créé
        assert_eq!(ecrire_favoris(&exemple(), &[]).unwrap(), exemple());
        // varint non canonique dans une valeur : conservé tant que l'entrée n'est pas modifiée
        let nc = encode(&[Field { num: 15, wire: 2, data: encode(&[entree_brute(5, encode(&[Field { num: 3, wire: 0, data: vec![0x81, 0x00] }]), false)]) }]);
        let l = lire_favoris(&nc).unwrap();
        assert_eq!(l[0].position, 1);
        assert_eq!(ecrire_favoris(&nc, &l).unwrap(), nc);
    }

    #[test]
    fn favoris_modifier_une_entree_garde_inconnus_et_le_reste() {
        let b = reglages_favoris();
        let mut l = lire_favoris(&b).unwrap();
        l[1].surnom = "Autre".into(); l[1].replie = false;        // catégorie : champ inconnu 40 conservé
        l[2].position = 5;                                          // salon : champ inconnu 40 de la valeur conservé
        let n = ecrire_favoris(&b, &l).unwrap();
        assert_ne!(n, b);
        let l2 = lire_favoris(&n).unwrap();
        assert_eq!(l2, l);
        assert!(identique_hors_champ(&b, &n, 15));
        // le message 15 : champs voisins intacts
        let (fa, fb) = (parse(&get_message(&b, &[15]).unwrap()).unwrap(), parse(&get_message(&n, &[15]).unwrap()).unwrap());
        for num in [2u32, 3, 90] { assert_eq!(fa.iter().filter(|f| f.num == num).collect::<Vec<_>>(), fb.iter().filter(|f| f.num == num).collect::<Vec<_>>()); }
        // entrées inchangées : mêmes octets ; entrées modifiées : champ 77 de l'entrée et 40 de la valeur conservés
        let ea: Vec<&Field> = fa.iter().filter(|f| f.num == 1).collect();
        let eb: Vec<&Field> = fb.iter().filter(|f| f.num == 1).collect();
        assert_eq!(ea[0], eb[0]); assert_eq!(ea[3], eb[3]);
        assert_eq!(get_varint(&eb[1].data, &[77]), Some(5));
        assert_eq!(get_varint(&eb[1].data, &[2, 40]), Some(9));
        assert_eq!(get_string(&eb[1].data, &[2, 1]).as_deref(), Some("Autre"));
        assert_eq!(get_varint(&eb[2].data, &[2, 40]), Some(9));
        assert!(get_message(&eb[2].data, &[2, 5]).is_some(), "channel_type (5) conservé");
        // retour aux valeurs d'origine : mêmes favoris, reste intact
        let r = ecrire_favoris(&n, &lire_favoris(&b).unwrap()).unwrap();
        assert_eq!(lire_favoris(&r).unwrap(), lire_favoris(&b).unwrap());
        assert!(identique_hors_champ(&b, &r, 15));
    }

    #[test]
    fn favoris_ajout_retrait_ordre_et_patch() {
        let b = reglages_favoris();
        let mut l = lire_favoris(&b).unwrap();
        l.push(Favori { id: 300, surnom: "".into(), genre: FAV_SALON, position: 3, parent: CAT, replie: false });
        l.remove(0);
        let n = ecrire_favoris(&b, &l).unwrap();
        assert_eq!(lire_favoris(&n).unwrap(), l);
        for num in [6u32, 8, 11, 500] { assert_eq!(get_message(&n, &[num]), get_message(&b, &[num])); }
        let nums: Vec<u32> = parse(&n).unwrap().iter().map(|f| f.num).collect();
        assert_eq!(nums, parse(&b).unwrap().iter().map(|f| f.num).collect::<Vec<_>>());
        // le PATCH n'embarque que le champ 15, complet
        let p = parse(&partial_patch(&n, &[15]).unwrap()).unwrap();
        assert_eq!(p.len(), 1); assert_eq!(p[0].num, 15);
        assert!(lire_favoris(&encode(&p)).unwrap() == l);
        // tout retirer : les autres champs du message 15 (muted…) survivent
        let v = ecrire_favoris(&b, &[]).unwrap();
        assert_eq!(lire_favoris(&v).unwrap(), vec![]);
        assert_eq!(get_varint(&v, &[15, 2]), Some(1));
        assert!(identique_hors_champ(&b, &v, 15));
    }

    #[test]
    fn favoris_depuis_zero_et_cas_limites() {
        let b = exemple();
        let l = vec![Favori { id: u64::MAX, surnom: "é".into(), genre: FAV_CATEGORIE, position: u32::MAX, parent: 0, replie: true },
                     Favori { id: 1, surnom: "".into(), genre: FAV_SALON, position: 0, parent: u64::MAX, replie: false }];
        let n = ecrire_favoris(&b, &l).unwrap();
        assert_eq!(lire_favoris(&n).unwrap(), l);
        // champ créé à sa place canonique (avant les numéros supérieurs), le reste intact
        let nums: Vec<u32> = parse(&n).unwrap().iter().map(|f| f.num).collect();
        assert_eq!(nums, vec![8, 11, 15, 500, 6]);
        for num in [6u32, 8, 11, 500] { assert_eq!(get_message(&n, &[num]), get_message(&b, &[num])); }
        // refus : tampon illisible, champ 15 de mauvais type, entrée illisible
        assert!(ecrire_favoris(&[0x0b], &l).is_none());
        assert!(ecrire_favoris(&[0x78, 0x01], &l).is_none());
        let mauvais = encode(&[Field { num: 15, wire: 2, data: encode(&[Field { num: 1, wire: 2, data: vec![0x08, 0x01] }]) }]);
        assert!(lire_favoris(&mauvais).is_none() && ecrire_favoris(&mauvais, &l).is_none());
        let sans_cle = encode(&[Field { num: 15, wire: 2, data: encode(&[Field { num: 1, wire: 2, data: encode(&[Field { num: 2, wire: 2, data: vec![] }]) }]) }]);
        assert!(lire_favoris(&sans_cle).is_none());
    }

    #[test]
    fn favoris_cle_repetee_et_message_15_en_deux_morceaux() {
        let a = encode(&[Field { num: 15, wire: 2, data: encode(&[entree_brute(7, val_brute("", FAV_SALON, 1, 0, false, false), false)]) }]);
        let c = encode(&[Field { num: 15, wire: 2, data: encode(&[entree_brute(7, val_brute("", FAV_SALON, 4, 0, false, false), false), entree_brute(8, val_brute("", FAV_SALON, 2, 0, false, false), false)]) }]);
        let buf = [a, vec![0x18, 0x01], c].concat(); // champ 3 (varint) entre les deux morceaux
        let l = lire_favoris(&buf).unwrap();
        assert_eq!(l.iter().map(|x| (x.id, x.position)).collect::<Vec<_>>(), vec![(7, 4), (8, 2)]);
        assert_eq!(ecrire_favoris(&buf, &l).unwrap(), buf);
        let mut l2 = l.clone(); l2[1].position = 9;
        let n = ecrire_favoris(&buf, &l2).unwrap();
        assert_eq!(lire_favoris(&n).unwrap(), l2);
        assert_eq!(get_varint(&n, &[3]), Some(1));
    }

    #[test]
    fn listes_d_identifiants() {
        let buf = exemple();
        assert_eq!(get_ids(&buf, &[8, 3]).unwrap(), vec![u64::from_le_bytes([1, 2, 3, 4, 5, 6, 7, 8])]);
        assert_eq!(get_ids(&buf, &[8, 16]).unwrap(), Vec::<u64>::new());
        // ajout puis retrait : le reste du message est conservé, seul le champ de premier niveau 8 est touché
        let (b2, tops) = editer_ids(&buf, &[8, 16], &[5, 6, 5], &[]).unwrap();
        assert_eq!(tops, vec![8]);
        assert_eq!(get_ids(&b2, &[8, 16]).unwrap(), vec![5, 6]);
        assert_eq!(get_ids(&b2, &[8, 3]).unwrap(), get_ids(&buf, &[8, 3]).unwrap());
        assert_eq!(get_varint(&b2, &[8, 32]), Some(2));
        let (b3, _) = editer_ids(&b2, &[8, 16], &[7], &[5]).unwrap();
        assert_eq!(get_ids(&b3, &[8, 16]).unwrap(), vec![6, 7]);
        // sans changement : aucun champ touché
        let (b4, tops) = editer_ids(&b3, &[8, 16], &[6], &[99]).unwrap();
        assert!(tops.is_empty()); assert_eq!(b4, b3);
        // vider la liste retire le champ
        let (b5, _) = editer_ids(&b3, &[8, 16], &[], &[6, 7]).unwrap();
        assert_eq!(get_ids(&b5, &[8, 16]).unwrap(), Vec::<u64>::new());
        // occurrences isolées (non packées) lues aussi
        let m = encode(&[Field { num: 16, wire: 1, data: 4u64.to_le_bytes().to_vec() }, Field { num: 16, wire: 1, data: 9u64.to_le_bytes().to_vec() }]);
        let top = encode(&[Field { num: 8, wire: 2, data: m }]);
        assert_eq!(get_ids(&top, &[8, 16]).unwrap(), vec![4, 9]);
    }
}
