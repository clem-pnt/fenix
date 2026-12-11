#!/usr/bin/env python3
"""Inventory of official-client actions (REST endpoints, gateway dispatch
handlers, gateway opcodes sent) versus what Phoenix implements.

Usage: actions_inventory.py [--client-js web.<hash>.js] [--repo .] [--md out.md] [--json out.json]

Client side (read from the client JS bundle in the local cache, nothing is fetched):
  * REST: the `Endpoints` constant map (KEY:"/path" or KEY:(a,b)=>`/path/${a}`),
    located as the contiguous run of such pairs that contains USER_GUILD_SETTINGS.
  * Dispatch: the gateway socket handler registry, i.e. every name passed to the
    two helpers `function X(e,t){for(let n of e)R[n]={preload:()=>null,dispatch:t}}`
    and its preload twin. Events not in that registry are never handled.
  * Opcodes: the opcode enum (contains HELLO=10) and the ones actually sent
    (`send(<enum>.NAME`).
Phoenix side: string literals in crates/*/src (examples and tests excluded).
  * REST path literals and format! templates, `{x}` normalised to `{}`.
  * Event names matched in the gateway dispatch (`"MESSAGE_CREATE" =>`) or anywhere.
  * Opcodes: `op::NAME` used outside its definition, or `op: N` raw sends.
Re-run after every client update; the output is deterministic.
"""
import argparse, glob, json, os, re, sys

HOME = os.path.expanduser("~")
DEFAULT_JS_GLOB = HOME + "/fenix-ref/current-client/*/web.*.js"

# Feature category from the endpoint key / event name, with priority and
# whether a desktop chat client needs it. First match wins.
# Exact names first (gateway session sync events that keep clients consistent).
EXACT = {k: ("Gateway session sync", "P0", True) for k in (
    "INITIAL_GUILD", "STATE_UPDATE", "DELETED_ENTITY_IDS", "PRESENCES_REPLACE", "CHANNEL_SYNC",
    "LAST_MESSAGES", "VOICE_STATE_UPDATE_BATCH", "FORUM_UNREADS", "USER_NON_CHANNEL_ACK",
    "RECENT_MENTION_DELETE", "CHANNEL_MEMBER_COUNT_UPDATE", "USER_NOTE_UPDATE", "NOTIFICATION_SETTINGS_UPDATE")}

CATS = [
    (r"ADS|AGE_SIGNAL|AGE_VERIFICATION|AI|CONJURE|CONJURING|FAMILY_CENTER|ORDER|POMELO|SOCIAL_LAYER|STOREFRONT|GRAVITY|HOLIDAY|PROGRAM|TENURE|WALLET|WISHLIST|CONFERENCE|SAFETY|SAFETY_FLOWS|CHECKPOINT|DSA|DEVICES|SSO|LIBRARY|GOOGLE|SAMSUNG|CAMPAIGN|LAYOUT|TUTORIAL|DISMISSIBLE|VIDEO_FILTER|CLIPS|ACCOUNT_REVERT|JOIN_ADMIN_SERVER|GENERATED_POOL|MEDIA_POST|CONVERSATION_SUMMARY|INTERACTION_IFRAME|CONTENT_INVENTORY|MY_CONTENT_INVENTORY|ACHIEVEMENT|BADGE", "Not used by a chat client (ads, AI, age checks, family centre, clips, ...)", "P3", False),
    (r"GIFS|GIPHY|TENOR|KLIPY|UNFURL_EMBED|SUGGESTED_SEARCHES|FORCE_SEND_PROMPT", "Messaging (GIF picker, embeds, search)", "P1", True),
    (r"NOTIF_CENTER", "Notifications", "P1", True),
    (r"AUTHENTICATOR|AUTHORIZE_IP|CONNECT_REQUEST|JOIN_REQUEST|SETTINGS_CONSENT", "Account / auth", "P2", True),
    # (regex on KEY, feature, priority, needed)
    (r"BILLING|PAYMENT|STORE|SKU|ENTITLEMENT|SUBSCRIPTION|PREMIUM|PROMOTION|GIFT|PRICE|PURCHASE|BOOST|BOOSTS|GUILD_BOOST|POWERUP|APPLIED|COLLECTIBLES|VIRTUAL_CURRENCY|ORBS|STRIPE|ADYEN|BRAINTREE|PAYPAL|INVOICE|CHECKOUT|REFERRAL|TRIAL|DROPS|QUEST|HARVEST|CREATOR_MONETIZATION|MONETIZATION|SHOP|BOUNTY|PERKS|OFFER", "Billing / Nitro / Shop / Quests", "P3", False),
    (r"DEVELOPER|OAUTH|TEAM|^APPLICATION|APPLICATION|BOT|WEBHOOK|ACTIVITY_|ACTIVITIES|EMBEDDED|LOBBY|LOBBIES|GAME|DETECTABLE|STORE_LISTING|BRANCH|BUILD|MANIFEST|SAFETY_HUB|CLYDE|CONSOLE|XBOX|PLAYSTATION|CONNECTION|SPOTIFY|TWITCH|STREAMER|PROVISIONAL|PARTNER|DIRECTORY|HUB|STUDENT|EMAIL_DOMAIN|CLAN|TAG", "Apps / Activities / Connections / Hubs", "P3", False),
    (r"SCIENCE|METRICS|TRACK|EXPERIMENT|ANALYTICS|REPORT|DEBUG|SURVEY|FEEDBACK|RTC_QUALITY|CRASH|NETWORKING|LOG", "Telemetry / reports", "P3", False),
    (r"AUTH|LOGIN|LOGOUT|REGISTER|MFA|PASSWORD|TOTP|SMS|WEBAUTHN|VERIFY|CAPTCHA|PHONE|EMAIL|FINGERPRINT|REMOTE_AUTH|HANDOFF|SESSION|DISABLE_ACCOUNT|DELETE_ACCOUNT", "Account / auth", "P2", True),
    (r"MESSAGE|ACK|READ_STATE|REACTION|PIN|ATTACHMENT|UPLOAD|TYPING|POLL|THREAD|FORUM|READ|ACKS|BULK_ACK|SEARCH|STICKER|EMOJI|SOUNDBOARD|SAVED|BOOKMARK|INBOX|MENTION|RECENT_MENTION|FORWARD", "Messaging", "P0", True),
    (r"VOICE|CALL|STREAM|RTC|STAGE|SPEAK", "Voice / calls / streams", "P1", True),
    (r"RELATIONSHIP|FRIEND|BLOCK|NOTE|PROFILE|PRESENCE|AVATAR|USER_SETTINGS|SETTINGS_PROTO|STATUS|AFFINIT|ME|USER", "Users / friends / profiles / settings", "P1", True),
    (r"CHANNEL|DM|PRIVATE|GROUP|RECIPIENT|INVITE", "Channels / DMs / invites", "P1", True),
    (r"GUILD|MEMBER|ROLE|BAN|PRUNE|AUDIT|AUTO_MODERATION|INTEGRATION|ONBOARDING|SCHEDULED_EVENT|WELCOME|TEMPLATE|VANITY|WIDGET|PERMISSION|MODERATION|DISCOVERY", "Servers / members / moderation", "P1", True),
    (r"NOTIFICATION|PUSH|SNOOZE", "Notifications", "P1", True),
]
# Core-path overrides: actions every daily user hits (P0) regardless of category.
P0_KEYS = re.compile(r"^(MESSAGES?|MESSAGE_ACK|BULK_ACK|CHANNEL_ACK|REACTIONS?|REACTION|PINS|PIN|TYPING|CHANNEL|USER_CHANNELS|USER_SETTINGS_PROTO|USER_GUILD_SETTINGS|ME|RELATIONSHIPS?|USER_PROFILE|GUILD_MEMBER|ATTACHMENTS|MESSAGE_.*|READY.*|CHANNEL_UNREAD_UPDATE|USER_SETTINGS_PROTO_UPDATE|USER_GUILD_SETTINGS_UPDATE|PRESENCE_UPDATE|TYPING_START|VOICE_STATE_UPDATE|GUILD_MEMBER_LIST_UPDATE|CHANNEL_CREATE|CHANNEL_UPDATE|CHANNEL_DELETE|GUILD_CREATE|GUILD_UPDATE|GUILD_DELETE|SESSIONS_REPLACE|USER_UPDATE|RELATIONSHIP_.*|THREAD_.*|NOTIFICATION_.*)$")

def _tok(rx):
    # each alternative matches whole "_"-separated tokens (optional plural S),
    # so QUEST does not match REQUEST and TAG does not match STAGE.
    alts = [a.strip("^").replace("\\b", "") for a in rx.split("|")]
    return re.compile("(?:^|_)(?:%s)S?(?=_|$)" % "|".join(alts))

CATS = [(_tok(rx), f, pr, n) for rx, f, pr, n in CATS]

# Phoenix may use an older but still served route for the same action.
ALIASES = {
    "/channels/{}/messages/pins": "/channels/{}/pins",
    "/channels/{}/messages/pins/{}": "/channels/{}/pins/{}",
}

def categorize(key):
    if key in EXACT:
        return EXACT[key]
    for rx, feat, pri, needed in CATS:
        if rx.search(key):
            if needed and P0_KEYS.match(key):
                pri = "P0"
            return feat, pri, needed
    return "Other", "P2", True

def norm_path(p):
    p = p.split("?")[0]
    p = re.sub(r"\$\{[^}]*\}", "{}", p)
    p = re.sub(r"\{[^}]*\}", "{}", p)
    p = re.sub(r"https?://[^/]+(/api(/v\d+)?)?", "", p)
    p = p.replace("//", "/").rstrip("/")
    return p or "/"

def generic(p):
    # treat @me as an id segment too, so /users/@me/x matches /users/{}/x
    p = re.sub(r"/\d+(?=/|$)", "/{}", p)
    return re.sub(r"/@me(?=/|$)", "/{}", p)

def client_inventory(js):
    s = open(js, encoding="utf-8", errors="replace").read()
    # REST endpoints
    pair = re.compile(r'([A-Z][A-Z0-9_]+):(?:"(/[^"]*)"|(?:\([\w,]*\)|\w+)=>`(/[^`]*)`)')
    runs, cur, last = [], [], -10**9
    for m in pair.finditer(s):
        if m.start() - last > 3000 and cur:
            runs.append(cur); cur = []
        cur.append((m.group(1), m.group(2) or m.group(3))); last = m.end()
    if cur: runs.append(cur)
    eps = next((r for r in runs if any(k == "USER_GUILD_SETTINGS" for k, _ in r)), [])
    endpoints = {}
    for k, p in eps:
        endpoints.setdefault(k, norm_path(p))
    # Dispatch registry
    d = re.search(r'function ([\w$]+)\(e,t\)\{for\(let n of e\)([\w$]+)\[n\]=\{preload:\(\)=>null,dispatch:t\}}function ([\w$]+)\(e,t,n\)\{for\(let i of e\)\2\[i\]=', s)
    events = set()
    if d:
        h1, h2 = re.escape(d.group(1)), re.escape(d.group(3))
        region = s[d.start(): d.start() + 400000]
        for m in re.finditer(r'(?<![\w$.])(?:%s|%s)\(\[((?:"[A-Z0-9_]+",?)+)\]' % (h1, h2), region):
            events.update(re.findall(r'"([A-Z0-9_]+)"', m.group(1)))
    # Opcodes
    ops = {}
    m = re.search(r'(\w)\[\1\.HELLO=10\]', s)
    if m:
        i = s.rfind("function(", 0, m.start())
        chunk = s[i: m.end() + 3000]
        for n, v in re.findall(r'\w\[\w\.([A-Z_]+)=(\d+)\]', chunk):
            ops.setdefault(n, int(v))
    sent = set(re.findall(r'send\(\w+\.([A-Z_]+)\b', s)) & set(ops)
    return endpoints, events, ops, sent

ROOTS = r"(?:users|channels|guilds|applications|interactions|invites|stickers|sticker-packs|gateway|auth|voice|science|experiments|oauth2|soundboard-sounds|soundboard-default-sounds|reporting|activities|emojis|emoji-packs|stage-instances|connections|lobbies|outbound-promotions|store|entitlements|billing|hub|quests|gifs|read-states|attachments|threads|friend-suggestions|discoverable-guilds|discovery|unfurler|messages|integrations|guild-events|safety-hub|users-search|shop|collectibles-shop)"
# Guard allow-lists and traps list paths Phoenix refuses or only tests; not usage.
SKIP_FILES = ("agent_scope.rs", "trap.rs")

def phoenix_inventory(repo):
    paths, text = set(), ""
    for f in sorted(glob.glob(repo + "/crates/*/src/**/*.rs", recursive=True)):
        if f.endswith(SKIP_FILES):
            continue
        t = open(f, encoding="utf-8").read().split("#[cfg(test)]")[0]  # drop unit tests
        text += "\n" + t
        # `let base = format!("/channels/{c}/x");` then format!("{base}/y")
        bases = dict(re.findall(r'let (\w+) = format!\(\s*"(/[^"]*)"', t))
        for v, rest in re.findall(r'"\{(\w+)\}(/[^"\s]*)"', t):
            if v in bases:
                paths.add(generic(norm_path(bases[v] + rest)))
        # Path substrings, no quote pairing (robust to char literals, raw strings).
        for m in re.finditer(r'(?<![\w/.:%{}-])/' + ROOTS + r'(?:/[^\s"\'?,)\]\\]*)?', t):
            paths.add(generic(norm_path(m.group(0))))
    names = set(re.findall(r'"([A-Z][A-Z0-9_]{3,})"', text))
    op_used = set(re.findall(r'op::([A-Z_]+)', text))
    raw_ops = {int(x) for x in re.findall(r"\bop: (\d+),", text)}
    raw_ops |= {int(x) for x in re.findall(r'"op":\s*(\d+)', text)}
    return paths, names, op_used, raw_ops, text

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--client-js")
    ap.add_argument("--repo", default=os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
    ap.add_argument("--md"); ap.add_argument("--json")
    a = ap.parse_args()
    js = a.client_js or max(glob.glob(DEFAULT_JS_GLOB), key=os.path.getmtime)
    endpoints, events, ops, sent = client_inventory(js)
    paths, names, op_used, raw_ops, _ = phoenix_inventory(a.repo)
    rows = []
    for k, p in sorted(endpoints.items()):
        feat, pri, needed = categorize(k)
        # a client `{}` segment also matches a literal segment Phoenix hard-codes
        # (e.g. threads/archived/{} vs threads/archived/public)
        pats = [re.compile("^" + re.escape(generic(x)).replace(r"\{\}", "[^/]+") + "$") for x in {p, ALIASES.get(p, p)}]
        done = any(pt.match(q) for pt in pats for q in paths)
        rows.append(dict(kind="rest", key=k, path=p, feature=feat, priority=pri,
                         status="done" if done else ("missing" if needed else "not needed")))
    for e in sorted(events):
        feat, pri, needed = categorize(e)
        done = e in names
        rows.append(dict(kind="dispatch", key=e, path="", feature=feat, priority=pri,
                         status="done" if done else ("missing" if needed else "not needed")))
    for n, v in sorted(ops.items(), key=lambda x: x[1]):
        if n not in sent: continue
        done = n in op_used or v in raw_ops
        rows.append(dict(kind="opcode", key="%s (%d)" % (n, v), path="", feature="Gateway", priority="P1",
                         status="done" if done else "missing"))
    summary = {}
    for r in rows:
        summary.setdefault(r["kind"], {}).setdefault(r["status"], 0)
        summary[r["kind"]][r["status"]] += 1
    out = dict(client_js=os.path.basename(js), summary=summary, rows=rows)
    if a.json:
        json.dump(out, open(a.json, "w"), indent=1)
    if a.md:
        L = ["<!-- generated by scripts/parity/actions_inventory.py from %s; do not edit by hand -->" % os.path.basename(js), "",
             "| kind | done | missing | not needed |", "|---|---|---|---|"]
        for k in ("rest", "dispatch", "opcode"):
            c = summary.get(k, {})
            L.append("| %s | %d | %d | %d |" % (k, c.get("done", 0), c.get("missing", 0), c.get("not needed", 0)))
        for kind, title in (("opcode", "Gateway opcodes sent by the client"), ("dispatch", "Gateway dispatch events handled by the client"), ("rest", "REST endpoints (client `Endpoints` map)")):
            L += ["", "### " + title, "", "| key | path | feature | priority | Phoenix |", "|---|---|---|---|---|"]
            order = {"missing": 0, "done": 1, "not needed": 2}
            for r in sorted((r for r in rows if r["kind"] == kind), key=lambda r: (order[r["status"]], r["priority"], r["key"])):
                L.append("| `%s` | %s | %s | %s | %s |" % (r["key"], "`%s`" % r["path"] if r["path"] else "", r["feature"], r["priority"], r["status"]))
        gen = "\n".join(L) + "\n"
        B, E = "<!-- BEGIN GENERATED -->\n", "<!-- END GENERATED -->\n"
        old = open(a.md).read() if os.path.exists(a.md) else ""
        if B in old and E in old:  # keep the hand-written sections around the tables
            gen = old.split(B)[0] + B + gen + E + old.split(E, 1)[1]
        open(a.md, "w").write(gen)
    print(json.dumps(dict(client_js=out["client_js"], summary=summary)))

if __name__ == "__main__":
    main()
