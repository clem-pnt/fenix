use std::collections::BTreeSet;

#[derive(Default, Debug, Clone, PartialEq)]
pub struct Pins {
    pub pinned: BTreeSet<u64>,
    pub favorites: BTreeSet<u64>,
    pub show_all: BTreeSet<u64>,
}

impl Pins {
    pub fn parse(s: &str) -> Self {
        let mut p = Self::default();
        for line in s.lines() {
            let mut it = line.split_whitespace();
            let set = match it.next() {
                Some("pinned") => &mut p.pinned,
                Some("favorites") => &mut p.favorites,
                Some("show_all") => &mut p.show_all,
                _ => continue,
            };
            set.extend(it.filter_map(|x| x.parse::<u64>().ok()));
        }
        p
    }

    pub fn serialize(&self) -> String {
        let line = |k: &str, s: &BTreeSet<u64>| {
            let v: Vec<String> = s.iter().map(u64::to_string).collect();
            format!("{k} {}\n", v.join(" "))
        };
        format!(
            "{}{}{}",
            line("pinned", &self.pinned),
            line("favorites", &self.favorites),
            line("show_all", &self.show_all)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut p = Pins::default();
        p.pinned.insert(5);
        p.favorites.extend([1, 2]);
        assert_eq!(Pins::parse(&p.serialize()), p);
    }
}
