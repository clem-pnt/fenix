//! Transport réseau interchangeable. Sur Android en mode Discord, la plateforme fournit un transport
//! OkHttp (même pile HTTP/TLS que l'appli officielle) ; ailleurs, reqwest + tungstenite.
use futures_util::{SinkExt, StreamExt};
use std::future::Future;
use std::pin::Pin;
use tokio::sync::mpsc as tmpsc;

#[derive(Clone, Debug)]
pub struct HttpReq {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}
impl HttpReq {
    pub fn new(method: &'static str, url: impl Into<String>) -> Self { HttpReq { method, url: url.into(), headers: vec![], body: None } }
    pub fn header(mut self, k: &str, v: impl Into<String>) -> Self { self.headers.push((k.to_string(), v.into())); self }
    pub fn json(mut self, v: &impl serde::Serialize) -> Self {
        self.body = Some(serde_json::to_vec(v).unwrap_or_default());
        self.header("content-type", "application/json")
    }
}

#[derive(Debug, Default)]
pub struct HttpResp { pub status: u16, pub headers: Vec<(String, String)>, pub body: Vec<u8> }
impl HttpResp {
    pub fn ok(&self) -> bool { (200..300).contains(&self.status) }
    pub fn header(&self, k: &str) -> Option<&str> { self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str()) }
    pub fn json<T: serde::de::DeserializeOwned>(&self) -> Result<T, String> { serde_json::from_slice(&self.body).map_err(|e| e.to_string()) }
}

#[derive(Debug)]
pub enum WsIn { Text(String), Binary(Vec<u8>), Closed(u16, String) }
#[derive(Debug)]
pub enum WsOut { Text(String), Close }

pub type BoxFut<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type WsPair = (tmpsc::UnboundedSender<WsOut>, tmpsc::UnboundedReceiver<WsIn>);

pub trait Transport: Send + Sync {
    fn http(&self, r: HttpReq) -> BoxFut<Result<HttpResp, String>>;
    fn ws(&self, url: String, headers: Vec<(String, String)>) -> BoxFut<Result<WsPair, String>>;
}

/// Transport par défaut (bureau, faux backend) : reqwest + tokio-tungstenite.
pub struct Reqwest { c: reqwest::Client }
impl Reqwest {
    pub fn new() -> Self {
        Reqwest { c: reqwest::Client::builder().cookie_store(true).tls_backend_preconfigured(tls_config()).build().unwrap() }
    }
}

/// TLS avec les racines Mozilla embarquées : le vérificateur « plateforme » de reqwest exige
/// une initialisation JNI sur Android (panique sinon) et n'apporte rien ici.
pub fn tls_config() -> rustls::ClientConfig {
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let provider = std::sync::Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut c = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("versions TLS")
        .with_root_certificates(roots)
        .with_no_client_auth();
    c.alpn_protocols = vec![b"http/1.1".to_vec()];
    c
}
impl Transport for Reqwest {
    fn http(&self, r: HttpReq) -> BoxFut<Result<HttpResp, String>> {
        let c = self.c.clone();
        Box::pin(async move {
            let m = reqwest::Method::from_bytes(r.method.as_bytes()).map_err(|e| e.to_string())?;
            let mut rb = c.request(m, &r.url);
            for (k, v) in &r.headers { rb = rb.header(k.as_str(), v.as_str()); }
            if let Some(b) = r.body { rb = rb.body(b); }
            let resp = rb.send().await.map_err(|e| e.to_string())?;
            let status = resp.status().as_u16();
            let headers = resp.headers().iter().map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string())).collect();
            let body = resp.bytes().await.map_err(|e| e.to_string())?.to_vec();
            Ok(HttpResp { status, headers, body })
        })
    }
    fn ws(&self, url: String, headers: Vec<(String, String)>) -> BoxFut<Result<WsPair, String>> {
        use tokio_tungstenite::tungstenite::{client::IntoClientRequest, Message as M};
        Box::pin(async move {
            let mut req = url.into_client_request().map_err(|e| e.to_string())?;
            for (k, v) in headers {
                if let (Ok(k), Ok(v)) = (k.parse::<tokio_tungstenite::tungstenite::http::HeaderName>(), v.parse()) { req.headers_mut().insert(k, v); }
            }
            let (ws, _) = tokio_tungstenite::connect_async(req).await.map_err(|e| e.to_string())?;
            let (mut tx, mut rx) = ws.split();
            let (in_tx, in_rx) = tmpsc::unbounded_channel();
            let (out_tx, mut out_rx) = tmpsc::unbounded_channel::<WsOut>();
            tokio::spawn(async move {
                while let Some(o) = out_rx.recv().await {
                    let m = match o { WsOut::Text(t) => M::Text(t.into()), WsOut::Close => M::Close(None) };
                    let close = matches!(m, M::Close(_));
                    if tx.send(m).await.is_err() || close { break; }
                }
            });
            tokio::spawn(async move {
                while let Some(m) = rx.next().await {
                    let e = match m {
                        Ok(M::Text(t)) => WsIn::Text(t.to_string()),
                        Ok(M::Binary(b)) => WsIn::Binary(b.to_vec()),
                        Ok(M::Close(f)) => { let _ = in_tx.send(WsIn::Closed(f.as_ref().map(|f| f.code.into()).unwrap_or(1005), f.map(|f| f.reason.to_string()).unwrap_or_default())); return; }
                        Ok(_) => continue,
                        Err(e) => { let _ = in_tx.send(WsIn::Closed(1006, e.to_string())); return; }
                    };
                    if in_tx.send(e).is_err() { return; }
                }
                let _ = in_tx.send(WsIn::Closed(1006, "fin du flux".into()));
            });
            Ok((out_tx, in_rx))
        })
    }
}

#[cfg(test)]
mod tls_tests {
    #[test]
    #[ignore = "réseau"]
    fn https_with_embedded_roots() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let c = super::Reqwest::new();
        let s = rt.block_on(async { c.c.get("https://fenix.aragonite.fr/api/v9/gateway").send().await.map(|r| r.status()) });
        assert!(s.unwrap().is_success());
    }
}
