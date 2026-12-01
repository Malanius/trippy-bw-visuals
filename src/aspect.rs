//! Frame aspect ratio. The square view is the canonical one; other aspects show
//! more of the same corridor (wider: more wall at the sides, taller: more floor
//! and ceiling), never a stretched corridor.

use std::fmt;
use std::str::FromStr;

/// Most elongated aspect accepted, long side over short side.
const MAX_RATIO: u16 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Aspect {
    pub w: u16,
    pub h: u16,
}

impl Aspect {
    pub const SQUARE: Aspect = Aspect { w: 1, h: 1 };

    /// Pixel size with the given short side; the long side is rounded to an
    /// even number (H.264 needs even dimensions).
    pub fn fit(self, short: u16) -> (u16, u16) {
        let (s, l) = (u32::from(self.w.min(self.h)), u32::from(self.w.max(self.h)));
        let long = 2 * ((u32::from(short) * l + s) / (2 * s));
        // Bounded by MAX_RATIO * short, which callers keep within u16.
        let long = u16::try_from(long).unwrap_or(u16::MAX - 1);
        if self.w >= self.h {
            (long, short)
        } else {
            (short, long)
        }
    }
}

impl fmt::Display for Aspect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.w, self.h)
    }
}

impl FromStr for Aspect {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bad = || format!("expected W:H such as 16:9, 9:16 or 4:5, got {s:?}");
        let (w, h) = s.split_once(':').ok_or_else(bad)?;
        let w: u16 = w.trim().parse().map_err(|_| bad())?;
        let h: u16 = h.trim().parse().map_err(|_| bad())?;
        if w == 0 || h == 0 {
            return Err(bad());
        }
        let (s, l) = (u32::from(w.min(h)), u32::from(w.max(h)));
        if l > s * u32::from(MAX_RATIO) {
            return Err(format!(
                "aspect {w}:{h} is too elongated (at most {MAX_RATIO}:1)"
            ));
        }
        Ok(Self { w, h })
    }
}

#[cfg(test)]
mod tests {
    use super::Aspect;

    fn parse(s: &str) -> Aspect {
        s.parse().unwrap()
    }

    #[test]
    fn fits_common_formats() {
        assert_eq!(Aspect::SQUARE.fit(1080), (1080, 1080));
        assert_eq!(parse("16:9").fit(1080), (1920, 1080));
        assert_eq!(parse("9:16").fit(1080), (1080, 1920));
        assert_eq!(parse("4:5").fit(1080), (1080, 1350));
        assert_eq!(parse("16:9").fit(540), (960, 540));
        // 1080 * 7/3 = 2520; 540 * 21/9 = 1260.
        assert_eq!(parse("21:9").fit(540), (1260, 540));
    }

    #[test]
    fn long_side_is_even() {
        let (w, _) = parse("3:2").fit(541);
        assert_eq!(w % 2, 0);
    }

    #[test]
    fn rejects_bad_input() {
        for s in ["", "16", "16:0", "0:9", "a:b", "5:1", "1:5"] {
            assert!(s.parse::<Aspect>().is_err(), "{s}");
        }
        assert!("4:1".parse::<Aspect>().is_ok());
    }
}
