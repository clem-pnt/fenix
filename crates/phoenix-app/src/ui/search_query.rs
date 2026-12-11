use phoenix_api::rest::search::FilterKey;

pub use phoenix_search_ui::query::*;

use crate::app::PhoenixApp;

pub fn answers(app: &PhoenixApp, key: FilterKey, partial: &str) -> Vec<Answer> {
    let q = partial.trim().trim_start_matches(['@', '#']).to_lowercase();
    match key {
        FilterKey::From | FilterKey::Mentions => crate::ui::search_filters::user_options(app, &q)
            .into_iter()
            .take(MAX_ANSWERS)
            .map(|(id, value, label)| Answer {
                sub: Some(value.clone().into()),
                value,
                label,
                lead: AnswerLead::User(id),
            })
            .collect(),
        FilterKey::In if app.sel.guild.is_none() => app
            .dms
            .iter()
            .filter_map(|d| {
                let tag = crate::ui::search::dm_tag(app, *d);
                (!tag.is_empty() && fuzzy(&q, &tag)).then(|| Answer {
                    value: tag.to_string(),
                    label: tag,
                    sub: None,
                    lead: AnswerLead::Dm(*d),
                })
            })
            .take(MAX_ANSWERS)
            .collect(),
        FilterKey::In => crate::ui::search_filters::channel_options(app, &q)
            .into_iter()
            .take(MAX_ANSWERS)
            .map(|(kind, name)| Answer {
                value: name.to_string(),
                label: name,
                sub: None,
                lead: AnswerLead::Channel(kind),
            })
            .collect(),
        FilterKey::Has => HAS_VALUES
            .iter()
            .filter_map(|(_, t, glyph)| {
                let l = w(t);
                fuzzy(&q, &l).then(|| Answer {
                    value: l.clone(),
                    label: l.into(),
                    sub: None,
                    lead: AnswerLead::Glyph(glyph),
                })
            })
            .collect(),
        FilterKey::AuthorType => AUTHOR_VALUES
            .iter()
            .filter_map(|(_, t, glyph)| {
                let l = w(t);
                fuzzy(&q, &l).then(|| Answer {
                    value: l.clone(),
                    label: l.into(),
                    sub: None,
                    lead: AnswerLead::Glyph(glyph),
                })
            })
            .collect(),
        FilterKey::Pinned => ["true", "false"]
            .into_iter()
            .map(|v| Answer {
                value: v.into(),
                label: v.into(),
                sub: None,
                lead: AnswerLead::None,
            })
            .collect(),
        FilterKey::Before
        | FilterKey::After
        | FilterKey::On
        | FilterKey::LinkFrom
        | FilterKey::FileType
        | FilterKey::FileName => Vec::new(),
    }
}

pub fn cross_answers(app: &PhoenixApp, word: &str, skip_in: bool) -> Vec<(FilterKey, Vec<Answer>)> {
    cross_keys(skip_in)
        .into_iter()
        .filter_map(|k| {
            let list: Vec<Answer> = answers(app, k, word).into_iter().take(CROSS_MAX).collect();
            (!list.is_empty()).then_some((k, list))
        })
        .collect()
}
