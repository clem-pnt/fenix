use serde_json::Value;

pub const COMP_W: f32 = 1280.;
pub const COMP_H: f32 = 720.;
pub const PREMIUM: u8 = 0;
pub const BASIC: u8 = 1;
pub const MAX_ACTIVE: usize = 50;

pub use phoenix_base::discord_cache::unescape_js;

pub fn extract(js: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = js[from..].find("JSON.parse('") {
        let start = from + i + "JSON.parse('".len();
        let bytes = js.as_bytes();
        let mut j = start;
        while j < bytes.len() && !(bytes[j] == b'\'' && bytes[j - 1] != b'\\') {
            j += 1;
        }
        from = j.min(js.len());
        let raw = &js[start..from];
        if raw.contains("\"nm\":\"FrameEffect_")
            && let Ok(v) = serde_json::from_str::<Value>(&unescape_js(raw))
        {
            out.push(v);
        }
    }
    out
}

pub fn pick(list: &[Value], kind: u8, id: u32) -> Option<&Value> {
    if kind == BASIC {
        return list.first();
    }
    let premium = list.get(1..)?;
    if premium.is_empty() {
        return list.first();
    }
    premium
        .get(id as usize)
        .or_else(|| premium.get(id as usize % premium.len()))
}

pub fn with_image(anim: &Value, data_uri: &str) -> Value {
    let mut v = anim.clone();
    if let Some(assets) = v.get_mut("assets").and_then(Value::as_array_mut) {
        for a in assets.iter_mut() {
            if a.get("layers").is_none()
                && let Some(o) = a.as_object_mut()
            {
                o.insert("p".into(), Value::String(data_uri.to_owned()));
                o.insert("u".into(), Value::String(String::new()));
                o.insert("e".into(), Value::from(1));
            }
        }
    }
    v
}

pub fn geometry(w: f32, h: f32) -> (f32, f32, f32, f32) {
    let s = (w / COMP_W).max(h / COMP_H);
    let (iw, ih) = (COMP_W * s, COMP_H * s);
    ((w - iw) / 2., h - ih, iw, ih)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slice_anchors_bottom_centre() {
        let (l, t, w, h) = geometry(596., 335.25);
        assert!((w - 596.).abs() < 0.01 && (h - 335.25).abs() < 0.01);
        assert!(l.abs() < 0.01 && t.abs() < 0.01);
        let (l, t, w, h) = geometry(400., 400.);
        assert!((h - 400.).abs() < 0.01);
        assert!((l - (400. - w) / 2.).abs() < 0.01);
        assert!(t.abs() < 0.01);
    }

    #[test]
    fn extracts_effect_json() {
        let js = r#"var a=JSON.parse('{"nm":"FrameEffect_10-1_Out","fr":60,"ip":2,"op":81,"w":1280,"h":720,"assets":[{"id":"image_0","w":35,"h":35,"u":"","p":"","e":1}],"layers":[]}'),b=JSON.parse('{"x":1}'),c=JSON.parse('{"nm":"FrameEffect_01-1_Out","d":"it\'s"}');"#;
        let v = extract(js);
        assert_eq!(v.len(), 2);
        assert_eq!(v[1]["d"], "it's");
        assert_eq!(
            pick(&v, BASIC, 7).and_then(|x| x["nm"].as_str()),
            Some("FrameEffect_10-1_Out")
        );
        assert_eq!(
            pick(&v, PREMIUM, 0).and_then(|x| x["nm"].as_str()),
            Some("FrameEffect_01-1_Out")
        );
        let w = with_image(&v[0], "data:image/png;base64,AA");
        assert_eq!(w["assets"][0]["p"], "data:image/png;base64,AA");
        assert!((phoenix_media::lottie::duration(&v[0]).as_secs_f64() - 79. / 60.).abs() < 1e-6);
    }
}
