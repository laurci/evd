use crate::BraceletId;

// Pairwise-coprime intervals around 1 s: two bracelets that collide once
// only line up again after lcm(a, b) ms (~16 min), instead of every second.
pub const INTERVALS_MS: [u16; 11] = [967, 971, 977, 983, 991, 997, 1009, 1013, 1019, 1021, 1031];

pub const MAX_JITTER_MS: u16 = 10;

pub const fn interval_ms(id: BraceletId) -> u16 {
    let slot = id.serial() as usize % INTERVALS_MS.len();
    INTERVALS_MS[slot]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbouring_serials_get_different_intervals() {
        let a = interval_ms(BraceletId::from_serial(1));
        let b = interval_ms(BraceletId::from_serial(2));
        assert_ne!(a, b);
    }
}
