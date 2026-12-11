use phoenix_backend::types::{
    friends::{Affinity, parse_affinities, personalization_consented},
    home::{NavEvent, Relationship, RelationshipKind},
    presence::ActivityKind,
};
use phoenix_model::Id;

use super::model::*;
use crate::state::{FriendsTab, NavState, initial_tab, pending_badge};

fn rel(user: u64, kind: RelationshipKind, since: i64) -> Relationship {
    Relationship {
        user: Id(user),
        kind,
        nickname: None,
        since: Some(since),
        ignored: false,
        spam: false,
        note: None,
    }
}

fn game(key: &str, party: Option<&str>, start: i64) -> NowGame {
    NowGame {
        key: key.into(),
        name: key.into(),
        kind: ActivityKind::Playing,
        party: party.map(Into::into),
        start: Some(start),
        spotify: false,
        xbox: false,
    }
}

fn nf(user: u64, name: &str, voice: Option<u64>, activity: bool) -> NowFriend {
    NowFriend {
        user: Id(user),
        name: name.into(),
        voice: voice.map(Id),
        game: activity.then(|| game(name, None, 0)),
        stream: false,
    }
}

fn cards(
    friends: &[NowFriend],
    voice: &dyn Fn(Id) -> Vec<Id>,
    party: &dyn Fn(&str) -> Vec<Id>,
) -> Vec<NowCard> {
    let ctx = NowCtx {
        voice_members: voice,
        party_members: party,
        is_friend: &|u: Id| u.0 < 100,
        blocked: &|u: Id| u.0 == 666,
        undiscoverable: &|u: Id| u.0 >= 800 && u.0 < 900,
        weight: None,
    };
    now_cards(friends, &ctx)
}

#[test]
fn friends_in_one_voice_channel_share_a_card_with_the_other_members() {
    let mut friends = vec![
        nf(1, "alchi", Some(50), false),
        nf(2, "fox", Some(50), false),
        nf(3, "solo", None, true),
    ];
    friends[0].stream = true;
    let cards = cards(
        &friends,
        &|v| {
            if v == Id(50) {
                vec![Id(900), Id(2), Id(1)]
            } else {
                vec![]
            }
        },
        &|_| vec![],
    );
    assert_eq!(cards.len(), 2);
    assert_eq!(cards[0].voice, Some(Id(50)));
    assert_eq!(cards[0].priority, vec![Id(1), Id(2)]);
    assert_eq!(cards[0].partied, vec![Id(1), Id(2), Id(900)]);
    assert_eq!(cards[0].streams, vec![Id(1)]);
    assert_eq!(cards[1].priority, vec![Id(3)]);
}

#[test]
fn the_current_user_in_the_voice_channel_counts_in_the_title_after_the_friends() {
    let friends = [nf(1, "alchi", Some(50), false)];
    let cards = cards(&friends, &|_| vec![Id(500), Id(1)], &|_| vec![]);
    assert_eq!(cards[0].partied, vec![Id(1), Id(500)]);
    assert_eq!(header_line(&cards[0]), HeaderLine::InVoice);
}

#[test]
fn idle_friends_without_voice_or_activity_get_no_card() {
    let cards = cards(&[nf(1, "a", None, false)], &|_| vec![], &|_| vec![]);
    assert!(cards.is_empty());
}

#[test]
fn cards_follow_the_client_order() {
    let friends = [
        nf(1, "zed", None, true),
        nf(2, "amy", None, true),
        nf(3, "bob", Some(70), false),
        nf(4, "cat", Some(80), false),
        nf(5, "dan", Some(80), false),
    ];
    let cards = cards(&friends, &|_| vec![], &|_| vec![]);
    let first: Vec<u64> = cards.iter().map(|c| c.priority[0].0).collect();
    assert_eq!(first, vec![4, 3, 2, 1]);
}

#[test]
fn friends_in_one_game_party_share_a_card_with_the_party_members() {
    let mut a = nf(1, "amy", None, false);
    a.game = Some(game("123", Some("p1"), 10));
    let mut b = nf(2, "bob", None, false);
    b.game = Some(game("123", Some("p1"), 20));
    let solo = nf(3, "cat", None, true);
    let cards = cards(&[a, b, solo], &|_| vec![], &|p| {
        if p == "p1" {
            vec![Id(200), Id(2), Id(1)]
        } else {
            vec![]
        }
    });
    assert_eq!(cards.len(), 2);
    assert_eq!(cards[0].priority, vec![Id(1), Id(2)]);
    assert_eq!(cards[0].games.len(), 1);
    assert_eq!(cards[0].games[0].playing, vec![Id(2), Id(1), Id(200)]);
    assert_eq!(header_line(&cards[0]), HeaderLine::Timer);
}

#[test]
fn different_games_in_one_voice_channel_read_playing_multiple_games() {
    let mut a = nf(1, "amy", Some(50), false);
    a.game = Some(game("lol", None, 10));
    let mut b = nf(2, "bob", Some(50), false);
    b.game = Some(game("osu", None, 30));
    let cards = cards(&[a, b], &|_| vec![Id(1), Id(2)], &|_| vec![]);
    assert_eq!(header_line(&cards[0]), HeaderLine::Multiple);
    let order: Vec<&str> = cards[0].games.iter().map(|g| g.game.key.as_ref()).collect();
    assert_eq!(order, vec!["osu", "lol"]);
}

#[test]
fn a_single_member_header_follows_the_activity_type() {
    let mut a = nf(1, "amy", None, false);
    a.game = Some(NowGame {
        kind: ActivityKind::Listening,
        ..game("spotify", None, 0)
    });
    assert_eq!(
        header_line(&cards(&[a], &|_| vec![], &|_| vec![])[0]),
        HeaderLine::Listening
    );
}

#[test]
fn undiscoverable_voice_states_sink_the_card_or_drop_it() {
    let friends = [
        nf(1, "amy", Some(50), false),
        nf(2, "bob", Some(60), false),
        nf(3, "cat", Some(70), false),
    ];
    let voice = |v: Id| match v.0 {
        50 => vec![Id(1), Id(801)],
        60 => vec![Id(2)],
        _ => vec![Id(801), Id(802)],
    };
    let cards = cards(&friends, &voice, &|_| vec![]);
    let voices: Vec<Option<Id>> = cards.iter().map(|c| c.voice).collect();
    assert_eq!(voices, vec![Some(Id(60)), Some(Id(50))]);
}

#[test]
fn a_single_xbox_player_reads_playing_on_xbox() {
    let mut a = nf(1, "amy", None, false);
    a.game = Some(NowGame {
        xbox: true,
        ..game("xbox", None, 0)
    });
    assert_eq!(
        header_line(&cards(&[a], &|_| vec![], &|_| vec![])[0]),
        HeaderLine::Xbox
    );
    assert_eq!(spotify_artists("A; B; C"), "A, B, C");
}

#[test]
fn a_card_with_a_blocked_member_is_dropped() {
    let friends = [nf(1, "amy", Some(50), false)];
    assert!(cards(&friends, &|_| vec![Id(1), Id(666)], &|_| vec![]).is_empty());
}

#[test]
fn affinity_users_come_first_then_friends_without_duplicates() {
    let aff = |u: u64, rank: u32| Affinity {
        user: Id(u),
        communication_rank: rank,
        communication_probability: 0.,
        vc_probability: 0.,
    };
    let ids = now_playing_ids(&[aff(7, 3), aff(8, 16), aff(2, 1)], &[Id(1), Id(2)]);
    assert_eq!(ids, vec![Id(7), Id(2), Id(1)]);
}

#[test]
fn affinities_and_consent_parse_like_the_client() {
    let v = serde_json::json!({"user_affinities": [{"other_user_id": "42", "communication_rank": 3, "communication_probability": 0.5, "vc_probability": 0.25}, {"communication_rank": 1}]});
    assert_eq!(
        parse_affinities(&v),
        vec![Affinity {
            user: Id(42),
            communication_rank: 3,
            communication_probability: 0.5,
            vc_probability: 0.25
        }]
    );
    assert!(personalization_consented(
        &serde_json::json!({"personalization": {"consented": true}})
    ));
    assert!(!personalization_consented(
        &serde_json::json!({"usage_statistics": {"consented": true}})
    ));
    assert_eq!(affinity_sort(1), Some(AffinitySort::Voice));
    assert_eq!(affinity_sort(0), None);
}

#[test]
fn the_stream_hover_text_follows_the_client() {
    assert_eq!(stream_action(true, false), "friends.now_own_stream");
    assert_eq!(stream_action(false, true), "friends.now_watching_stream");
    assert_eq!(stream_action(false, false), "friends.now_watch_stream");
}

#[test]
fn facepile_shows_two_then_a_third_or_a_count() {
    assert_eq!(facepile(1), (1, None));
    assert_eq!(facepile(2), (2, None));
    assert_eq!(facepile(3), (3, None));
    assert_eq!(facepile(4), (2, Some(2)));
    assert_eq!(facepile(300), (2, Some(99)));
}

#[test]
fn single_member_cards_use_the_plain_name() {
    assert_eq!(card_title(&["Alchi".into()]), "Alchi");
    assert_eq!(card_title(&[]), "");
}

#[test]
fn three_member_cards_count_the_third() {
    let t = card_title(&["A".into(), "B".into(), "C".into()]);
    assert!(!t.contains('{'), "{t}");
    assert!(t.contains('1'), "{t}");
    assert!(!card_title(&["A".into(), "B".into(), "C".into(), "D".into()]).contains('{'));
}

#[test]
fn pending_hides_spam_and_ignored_incoming() {
    let mut spam = rel(1, RelationshipKind::Incoming, 0);
    spam.spam = true;
    let mut ignored = rel(2, RelationshipKind::Incoming, 0);
    ignored.ignored = true;
    let plain = rel(3, RelationshipKind::Incoming, 0);
    let out = rel(4, RelationshipKind::Outgoing, 0);
    let shown: Vec<u64> = [&spam, &ignored, &plain, &out]
        .iter()
        .filter(|r| in_tab(r, FriendsTab::Pending, false))
        .map(|r| r.user.0)
        .collect();
    assert_eq!(shown, vec![3, 4]);
    assert_eq!(
        pending_badge(&[spam.clone(), ignored.clone(), plain.clone(), out.clone()]),
        1
    );
    let mut nav = NavState {
        relationships: vec![spam, ignored, plain, out],
        ..Default::default()
    };
    nav.apply(NavEvent::GameRequests(vec![
        (Id(1), Id(50)),
        (Id(8), Id(50)),
    ]));
    nav.apply(NavEvent::GameRequest {
        user: Id(9),
        app: Id(51),
        incoming: true,
    });
    assert_eq!(
        nav.pending_requests(),
        3,
        "game requests count too, except from spam or ignored users"
    );
    nav.apply(NavEvent::GameRequest {
        user: Id(9),
        app: Id(51),
        incoming: false,
    });
    assert_eq!(nav.pending_requests(), 2);
}

#[test]
fn pending_incoming_newest_first_outgoing_by_name() {
    let mut v = vec![
        rel(1, RelationshipKind::Outgoing, 50),
        rel(2, RelationshipKind::Incoming, 10),
        rel(3, RelationshipKind::Incoming, 30),
        rel(4, RelationshipKind::Outgoing, 1),
    ];
    let names = |r: &Relationship| match r.user.0 {
        1 => "zed".to_owned(),
        4 => "amy".to_owned(),
        _ => "x".to_owned(),
    };
    order(&mut v, names, FriendsTab::Pending);
    assert_eq!(
        v.iter().map(|r| r.user.0).collect::<Vec<_>>(),
        vec![3, 2, 4, 1]
    );
}

#[test]
fn first_section_follows_the_client() {
    assert_eq!(
        initial_tab(&[rel(1, RelationshipKind::Friend, 0)]),
        FriendsTab::Online
    );
    assert_eq!(
        initial_tab(&[rel(1, RelationshipKind::Incoming, 0)]),
        FriendsTab::Pending
    );
    assert_eq!(
        initial_tab(&[rel(1, RelationshipKind::Outgoing, 0)]),
        FriendsTab::AddFriend
    );
}

#[test]
fn search_reads_username_nickname_and_global_name() {
    let mut r = rel(1, RelationshipKind::Friend, 0);
    r.nickname = Some("Bestie".into());
    assert!(matches_query(&r, "wumpus", Some("Wump"), "best"));
    assert!(matches_query(&r, "wumpus", None, "mpu"));
    assert!(!matches_query(&r, "wumpus", Some("Wump"), "zzz"));
}
