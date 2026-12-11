use gpui::SharedString;
use phoenix_backend::types::{
    friends::Affinity,
    home::{Relationship, RelationshipKind},
};
use phoenix_model::Id;

use crate::state::FriendsTab;

pub fn in_tab(r: &Relationship, tab: FriendsTab, online: bool) -> bool {
    match tab {
        FriendsTab::Online => r.kind == RelationshipKind::Friend && online,
        FriendsTab::All => r.kind == RelationshipKind::Friend,
        FriendsTab::Pending => {
            (r.kind == RelationshipKind::Incoming && !r.spam && !r.ignored)
                || r.kind == RelationshipKind::Outgoing
        }
        FriendsTab::Blocked => r.kind == RelationshipKind::Blocked,
        FriendsTab::AddFriend => false,
    }
}

pub fn order(rows: &mut [Relationship], key: impl Fn(&Relationship) -> String, tab: FriendsTab) {
    let rank = |k: RelationshipKind| match k {
        RelationshipKind::None => 0,
        RelationshipKind::Friend => 1,
        RelationshipKind::Blocked => 2,
        RelationshipKind::Incoming => 3,
        RelationshipKind::Outgoing => 4,
    };
    rows.sort_by_cached_key(|r| (rank(r.kind), key(r)));
    if tab == FriendsTab::Pending {
        rows.sort_by(|a, b| {
            rank(a.kind).cmp(&rank(b.kind)).then_with(|| {
                if a.kind == RelationshipKind::Incoming {
                    b.since.cmp(&a.since)
                } else {
                    std::cmp::Ordering::Equal
                }
            })
        });
    }
}

pub fn matches_query(r: &Relationship, username: &str, global: Option<&str>, q: &str) -> bool {
    q.is_empty()
        || [Some(username), r.nickname.as_deref(), global]
            .into_iter()
            .flatten()
            .any(|v| v.to_lowercase().contains(q))
}

pub const WUMPUS_WAVING: &str = "https://discord.com/assets/25c27c1328c986f6.svg";

pub const AFFINITY_RANK_MAX: u32 = 15;

pub const VOICE_AFFINITY_EXPERIMENT: &str = "2025-08-voice-user-affinity";

pub const AFFINITY_TTL: std::time::Duration = std::time::Duration::from_secs(8 * 3600);

pub fn now_playing_ids(affinities: &[Affinity], friends: &[Id]) -> Vec<Id> {
    let mut out: Vec<Id> = Vec::new();
    for u in affinities
        .iter()
        .filter(|a| a.communication_rank <= AFFINITY_RANK_MAX)
        .map(|a| a.user)
        .chain(friends.iter().copied())
    {
        if !out.contains(&u) {
            out.push(u);
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AffinitySort {
    Voice,
    Communication,
}

pub fn affinity_sort(bucket: i64) -> Option<AffinitySort> {
    match bucket {
        1 => Some(AffinitySort::Voice),
        2 => Some(AffinitySort::Communication),
        _ => None,
    }
}

#[derive(Default)]
pub struct AffinityState {
    pub list: Vec<Affinity>,
    pub fetched: Option<std::time::Instant>,
    pub fetching: bool,
    pub sort: Option<Option<AffinitySort>>,
    pub sort_fetching: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NowGame {
    pub key: SharedString,
    pub name: SharedString,
    pub kind: phoenix_backend::types::presence::ActivityKind,
    pub party: Option<SharedString>,
    pub start: Option<i64>,
    pub spotify: bool,
    pub xbox: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NowFriend {
    pub user: Id,
    pub name: SharedString,
    pub voice: Option<Id>,
    pub game: Option<NowGame>,
    pub stream: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CardGame {
    pub user: Id,
    pub game: NowGame,
    pub playing: Vec<Id>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NowCard {
    pub voice: Option<Id>,
    pub priority: Vec<Id>,
    pub partied: Vec<Id>,
    pub games: Vec<CardGame>,
    pub streams: Vec<Id>,
}

pub struct NowCtx<'a> {
    pub voice_members: &'a dyn Fn(Id) -> Vec<Id>,
    pub party_members: &'a dyn Fn(&str) -> Vec<Id>,
    pub is_friend: &'a dyn Fn(Id) -> bool,
    pub blocked: &'a dyn Fn(Id) -> bool,
    pub undiscoverable: &'a dyn Fn(Id) -> bool,
    pub weight: Option<&'a dyn Fn(Id) -> f64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroupKey {
    Voice(Id),
    Party(SharedString),
    User(Id),
}

pub fn by_weight(ids: &mut [Id], ctx: &NowCtx) {
    match ctx.weight {
        Some(w) => ids.sort_by(|a, b| w(*b).total_cmp(&w(*a))),
        None => ids.sort_by_key(|u| !(ctx.is_friend)(*u)),
    }
}

pub fn card_of(
    voice: Option<Id>,
    mut members: Vec<&NowFriend>,
    ctx: &NowCtx,
) -> (NowCard, bool, String) {
    if let Some(w) = ctx.weight {
        members.sort_by(|a, b| w(b.user).total_cmp(&w(a.user)));
    }
    let priority: Vec<Id> = members.iter().map(|f| f.user).collect();
    let streams: Vec<Id> = members
        .iter()
        .filter(|f| f.stream)
        .map(|f| f.user)
        .collect();
    let mut spotify = false;
    let mut games: Vec<CardGame> = Vec::new();
    for m in &members {
        let Some(g) = &m.game else { continue };
        spotify = g.spotify;
        if games.iter().any(|x| x.game.key == g.key) {
            continue;
        }
        let mut playing: Vec<Id> = match &g.party {
            Some(p) => (ctx.party_members)(p),
            None => members
                .iter()
                .filter(|f| f.game.as_ref().is_some_and(|x| x.key == g.key))
                .map(|f| f.user)
                .collect(),
        };
        playing.sort_by_key(|u| !(ctx.is_friend)(*u));
        games.push(CardGame {
            user: m.user,
            game: g.clone(),
            playing,
        });
    }
    games.sort_by(|a, b| {
        b.game
            .start
            .unwrap_or(0)
            .cmp(&a.game.start.unwrap_or(0))
            .then_with(|| a.game.name.cmp(&b.game.name))
    });
    let mut partied = priority.clone();
    if let Some(v) = voice {
        let mut here = (ctx.voice_members)(v);
        by_weight(&mut here, ctx);
        partied.extend(here.into_iter().filter(|u| !priority.contains(u)));
    }
    let names = members
        .iter()
        .map(|f| f.name.to_lowercase())
        .collect::<Vec<_>>()
        .join(" ");
    (
        NowCard {
            voice,
            priority,
            partied,
            games,
            streams,
        },
        spotify,
        names,
    )
}

pub fn now_cards(friends: &[NowFriend], ctx: &NowCtx) -> Vec<NowCard> {
    let mut groups: Vec<(GroupKey, Vec<&NowFriend>)> = Vec::new();
    for f in friends {
        let key = match (f.voice, f.game.as_ref().and_then(|g| g.party.clone())) {
            (Some(v), _) => GroupKey::Voice(v),
            (None, Some(p)) => GroupKey::Party(p),
            (None, None) => GroupKey::User(f.user),
        };
        match groups.iter().position(|(g, _)| *g == key) {
            Some(i) => groups[i].1.push(f),
            None => groups.push((key, vec![f])),
        }
    }
    let hidden = |c: &NowCard| -> (bool, bool) {
        let Some(v) = c.voice else {
            return (false, false);
        };
        let states = (ctx.voice_members)(v);
        let n = states.iter().filter(|u| (ctx.undiscoverable)(**u)).count();
        (n > 0, n > 0 && n == states.len())
    };
    let mut keyed: Vec<(NowCard, bool, String, bool)> = groups
        .into_iter()
        .map(|(key, members)| {
            card_of(
                if let GroupKey::Voice(v) = key {
                    Some(v)
                } else {
                    None
                },
                members,
                ctx,
            )
        })
        .filter_map(|(c, sp, names)| {
            let (some_hidden, all_hidden) = hidden(&c);
            let shown = (c.voice.is_some() || !c.games.is_empty() || !c.streams.is_empty())
                && !c.partied.iter().any(|u| (ctx.blocked)(*u))
                && !all_hidden;
            shown.then_some((c, sp, names, some_hidden))
        })
        .collect();
    keyed.sort_by(|(a, asp, an, ah), (b, bsp, bn, bh)| {
        let k = |c: &NowCard, sp: bool, h: bool| {
            (
                h,
                c.partied.len() <= 1,
                c.streams.is_empty(),
                c.voice.is_none(),
                c.games.is_empty(),
                sp,
            )
        };
        k(a, *asp, *ah)
            .cmp(&k(b, *bsp, *bh))
            .then_with(|| an.cmp(bn))
    });
    keyed.into_iter().map(|(c, ..)| c).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HeaderLine {
    Timer,
    Xbox,
    Twitch,
    Listening,
    Watching,
    InVoice,
    Multiple,
    Nothing,
}

pub fn header_line(card: &NowCard) -> HeaderLine {
    use phoenix_backend::types::presence::ActivityKind as K;
    if card.partied.len() == 1
        && let Some(g) = card.games.first()
    {
        return match g.game.kind {
            K::Playing if g.game.xbox => HeaderLine::Xbox,
            K::Playing => HeaderLine::Timer,
            K::Streaming => HeaderLine::Twitch,
            K::Listening => HeaderLine::Listening,
            K::Watching => HeaderLine::Watching,
            _ => HeaderLine::InVoice,
        };
    }
    match card.games.len() {
        0 if card.voice.is_some() => HeaderLine::InVoice,
        0 => HeaderLine::Nothing,
        1 => HeaderLine::Timer,
        _ => HeaderLine::Multiple,
    }
}

pub fn card_title(names: &[SharedString]) -> String {
    let a = names.first().map(|s| s.to_string()).unwrap_or_default();
    let b = names.get(1).map(|s| s.to_string()).unwrap_or_default();
    match names.len() {
        0 | 1 => a,
        2 => phoenix_i18n::t!("friends.now_two", user1 = a, user2 = b).to_string(),
        3 => phoenix_i18n::t!("friends.now_more_one", user1 = a, user2 = b, extras = 1).to_string(),
        n => phoenix_i18n::t!("friends.now_more", user1 = a, user2 = b, extras = n - 2).to_string(),
    }
}

pub fn facepile(total: usize) -> (usize, Option<usize>) {
    let shown = total.min(2);
    match total - shown {
        0 => (shown, None),
        1 => (shown + 1, None),
        rest => (shown, Some(rest.min(99))),
    }
}

pub fn game_key(a: &phoenix_backend::types::presence::Activity) -> SharedString {
    a.application_id
        .clone()
        .unwrap_or_else(|| format!("name:{}", a.name).into())
}

pub fn spotify_artists(state: &str) -> String {
    state.replace("; ", ", ")
}

pub fn stream_action(own: bool, watching: bool) -> &'static str {
    match (own, watching) {
        (true, _) => "friends.now_own_stream",
        (false, true) => "friends.now_watching_stream",
        (false, false) => "friends.now_watch_stream",
    }
}

pub const HOVER_TEXT_MS: u64 = 170;
