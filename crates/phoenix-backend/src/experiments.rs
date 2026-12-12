pub const ANNOUNCEMENT_COMPOSER: &str = "2026-02-announcement-composer";
pub const SOUNDBOARD_NEW_SOUNDS_BADGE: &str = "2026-10-soundboard-new-sounds-badge";
pub const A11Y_TARGET_SIZE: &str = "2026-09-a11y-chassis-target-size";
pub const NOTIFY_FRIENDS_ON_CUSTOM_STATUS: &str = "2026-11-notify-friends-on-custom-status-update";
pub const SINGLE_SKU_WIDE_HEADER: &str = "2026-10-slayer-storefront-single-sku-wide-header";

pub fn murmur3(key: &str) -> u32 {
    let data = key.as_bytes();
    let (c1, c2) = (0xcc9e_2d51u32, 0x1b87_3593u32);
    let mut h = 0u32;
    let (chunks, tail) = data.as_chunks::<4>();
    for c in chunks {
        let k = u32::from_le_bytes(*c)
            .wrapping_mul(c1)
            .rotate_left(15)
            .wrapping_mul(c2);
        h = (h ^ k)
            .rotate_left(13)
            .wrapping_mul(5)
            .wrapping_add(0xe654_6b64);
    }
    let mut k = 0u32;
    for (i, b) in tail.iter().enumerate() {
        k ^= u32::from(*b) << (8 * i);
    }
    if !tail.is_empty() {
        h ^= k.wrapping_mul(c1).rotate_left(15).wrapping_mul(c2);
    }
    h ^= data.len() as u32;
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^ (h >> 16)
}

pub fn bucket(list: &[(u32, i64)], name: &str) -> i64 {
    let h = murmur3(name);
    list.iter().find(|(x, _)| *x == h).map_or(0, |(_, b)| *b)
}
