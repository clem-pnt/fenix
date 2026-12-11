use phoenix_model::{ChannelKind, Id};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dest {
    First,
    Last,
    Category(Option<Id>),
}

pub type ChannelSlot = (Id, ChannelKind, Option<Id>, i32);

fn deltas(order: &[ChannelSlot]) -> Vec<(Id, i32)> {
    order
        .iter()
        .enumerate()
        .filter(|(i, c)| c.3 != *i as i32)
        .map(|(i, c)| (c.0, i as i32))
        .collect()
}

fn by_position(a: &ChannelSlot, b: &ChannelSlot) -> std::cmp::Ordering {
    (a.3, a.0.0).cmp(&(b.3, b.0.0))
}

pub fn category_order(chans: &[ChannelSlot]) -> Vec<ChannelSlot> {
    let mut cats: Vec<ChannelSlot> = chans
        .iter()
        .copied()
        .filter(|c| c.1 == ChannelKind::Category)
        .collect();
    cats.sort_by(by_position);
    cats
}

fn flattened(
    cats: &[ChannelSlot],
    chans: &[ChannelSlot],
    keep: impl Fn(ChannelKind) -> bool,
) -> Vec<ChannelSlot> {
    let under = |parent: Option<Id>| {
        let mut v: Vec<ChannelSlot> = chans
            .iter()
            .copied()
            .filter(|c| c.1 != ChannelKind::Category && c.2 == parent && keep(c.1))
            .collect();
        v.sort_by(by_position);
        v
    };
    let mut out = under(None);
    for c in cats {
        out.extend(under(Some(c.0)));
    }
    out
}

pub fn category_move(chans: &[ChannelSlot], cat: Id, last: bool) -> Vec<(Id, i32)> {
    let mut cats = category_order(chans);
    let Some(from) = cats.iter().position(|c| c.0 == cat) else {
        return Vec::new();
    };
    let moved = cats.remove(from);
    if last {
        cats.push(moved);
    } else {
        cats.insert(0, moved);
    }
    let mut out = deltas(&cats);
    let text = |k: ChannelKind| {
        matches!(
            k,
            ChannelKind::Text | ChannelKind::Announcement | ChannelKind::Forum
        )
    };
    let vocal = |k: ChannelKind| matches!(k, ChannelKind::Voice | ChannelKind::Stage);
    out.extend(deltas(&flattened(&cats, chans, text)));
    out.extend(deltas(&flattened(&cats, chans, vocal)));
    out
}

pub type MoveEntry = (Id, i32, Option<Option<Id>>);

pub fn move_entries(
    slots: &[ChannelSlot],
    channel: Id,
    parent: Option<Id>,
    dest: Dest,
) -> Vec<MoveEntry> {
    let siblings = |parent: Option<Id>| {
        slots
            .iter()
            .filter(move |c| c.2 == parent && c.0 != channel && c.1 != ChannelKind::Category)
            .map(|c| c.3)
    };
    match dest {
        Dest::First => vec![(
            channel,
            siblings(parent).min().unwrap_or(0).saturating_sub(1).max(0),
            None,
        )],
        Dest::Last => vec![(channel, siblings(parent).max().map_or(0, |p| p + 1), None)],
        Dest::Category(cat) => vec![(channel, siblings(cat).max().map_or(0, |p| p + 1), Some(cat))],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_land_next_to_their_siblings() {
        let slots = vec![
            (Id(1), ChannelKind::Category, None, 0),
            (Id(2), ChannelKind::Text, Some(Id(1)), 3),
            (Id(3), ChannelKind::Text, Some(Id(1)), 5),
            (Id(4), ChannelKind::Text, None, 1),
        ];
        assert_eq!(
            move_entries(&slots, Id(2), Some(Id(1)), Dest::First),
            vec![(Id(2), 4, None)]
        );
        assert_eq!(
            move_entries(&slots, Id(2), Some(Id(1)), Dest::Last),
            vec![(Id(2), 6, None)]
        );
        assert_eq!(
            move_entries(&slots, Id(2), Some(Id(1)), Dest::Category(None)),
            vec![(Id(2), 2, Some(None))]
        );
        assert_eq!(
            move_entries(&slots, Id(4), None, Dest::Category(Some(Id(9)))),
            vec![(Id(4), 0, Some(Some(Id(9))))]
        );
    }

    fn slot(id: u64, kind: ChannelKind, parent: Option<u64>, pos: i32) -> ChannelSlot {
        (Id(id), kind, parent.map(Id), pos)
    }

    #[test]
    fn moving_a_category_matches_the_client() {
        use ChannelKind::*;
        let chans = vec![
            slot(1, Category, None, 0),
            slot(2, Category, None, 1),
            slot(3, Category, None, 2),
            slot(10, Text, None, 0),
            slot(11, Text, Some(1), 1),
            slot(12, Text, Some(2), 2),
            slot(13, Text, Some(3), 3),
            slot(20, Voice, Some(3), 0),
            slot(21, Voice, Some(1), 1),
        ];
        assert_eq!(
            category_move(&chans, Id(3), false),
            vec![
                (Id(3), 0),
                (Id(1), 1),
                (Id(2), 2),
                (Id(13), 1),
                (Id(11), 2),
                (Id(12), 3)
            ]
        );
        assert_eq!(
            category_move(&chans, Id(1), true),
            vec![
                (Id(2), 0),
                (Id(3), 1),
                (Id(1), 2),
                (Id(12), 1),
                (Id(13), 2),
                (Id(11), 3)
            ]
        );
        assert_eq!(
            category_move(&chans, Id(3), true),
            vec![(Id(21), 0), (Id(20), 1)]
        );
    }
}
