use phoenix_api::{ClientProperties, RestClient, models::Snowflake};
use phoenix_app::discord_backend::store::{KeyringStore, TokenStore};

const TEST_GUILD: u64 = 1369382919948210248;
const SANDBOX: u64 = 1576039645127385188;

fn main() -> anyhow::Result<()> {
    phoenix_shots::isolate_prefs();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    rt.block_on(async move {
        let token = tokio::task::spawn_blocking(|| KeyringStore.load())
            .await?
            .map_err(anyhow::Error::msg)?
            .ok_or_else(|| anyhow::anyhow!("no token in keyring"))?;
        let rest = RestClient::new(token.expose(), ClientProperties::linux_desktop());
        let ch = rest.get_channel(Snowflake(SANDBOX)).await?;
        let guild = rest
            .request_json(reqwest::Method::GET, &format!("/guilds/{TEST_GUILD}"), None)
            .await?;
        let gname = guild["name"].as_str().unwrap_or_default();
        let cname = ch.name.clone().unwrap_or_default();
        anyhow::ensure!(
            ch.guild_id == Some(Snowflake(TEST_GUILD))
                && gname == "Aperture Sciences"
                && cname.contains("phoenix"),
            "refusing: channel/guild names do not match the sandbox channel"
        );
        println!("guard ok: {gname} / {cname}");
        let question =
            "[Test Phoenix] envoyé depuis le client Rust (Phoenix) — création de sondage";
        let answers = vec![
            ("Oui".to_string(), Some((None, "👍".to_string()))),
            ("Non".to_string(), Some((None, "👎".to_string()))),
            ("Sans avis".to_string(), None),
        ];
        let (mut body, headers) = phoenix_api::rest::forum::poll_send(question, &answers, 1, true);
        if let Ok(extra) = std::env::var("PROBE_EXTRA") {
            for (k, v) in
                serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&extra)?
            {
                body[k] = v;
            }
        }
        println!(
            "body keys {:?}",
            body.as_object()
                .map(|o| o.keys().cloned().collect::<Vec<_>>())
        );
        let sent = rest
            .request_json_with(
                reqwest::Method::POST,
                &format!("/channels/{SANDBOX}/messages"),
                Some(body),
                &headers,
            )
            .await?;
        let id = sent["id"].as_str().unwrap_or_default().to_string();
        let raw = rest
            .request_json(
                reqwest::Method::GET,
                &format!("/channels/{SANDBOX}/messages/{id}"),
                None,
            )
            .await?;
        let poll = &raw["poll"];
        println!("message {id} poll question {:?}", poll["question"]["text"]);
        println!(
            "allow_multiselect {} layout {} expiry {}",
            poll["allow_multiselect"], poll["layout_type"], poll["expiry"]
        );
        for a in poll["answers"].as_array().into_iter().flatten() {
            println!(
                "answer {} {} {}",
                a["answer_id"], a["poll_media"]["text"], a["poll_media"]["emoji"]
            );
        }
        anyhow::ensure!(
            poll["question"]["text"] == question
                && poll["answers"].as_array().map_or(0, |a| a.len()) == 3,
            "poll mismatch"
        );
        anyhow::Ok(())
    })
}
