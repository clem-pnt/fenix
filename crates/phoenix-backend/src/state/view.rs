use std::collections::HashSet;

use phoenix_model::Id;

pub struct ViewSlice {
    pub show_members: bool,
    pub revealed: HashSet<(Id, usize)>,
    pub utc_offset: i64,
}

impl ViewSlice {
    pub fn new(utc_offset: i64) -> Self {
        Self {
            show_members: true,
            revealed: HashSet::new(),
            utc_offset,
        }
    }
}
