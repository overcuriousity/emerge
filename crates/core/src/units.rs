//! Exact quantities, time and ID newtypes.

use serde::{Deserialize, Serialize};

/// A quantity of a good in thousandths of a unit, so that goods accounting is exact.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize)]
pub struct Qty(pub u64);

impl Qty {
    pub const ZERO: Qty = Qty(0);
    pub const UNIT: Qty = Qty(1000);

    pub fn units(n: u64) -> Qty {
        Qty(n.saturating_mul(1000))
    }

    /// Rounds down to a thousandth. Negative and non-finite values become zero.
    pub fn from_f64(x: f64) -> Qty {
        if !x.is_finite() || x <= 0.0 {
            return Qty::ZERO;
        }
        // The small offset keeps values such as 0.29 from landing one thousandth low.
        Qty((x * 1000.0 + 1e-6).floor() as u64)
    }

    pub fn as_f64(self) -> f64 {
        self.0 as f64 / 1000.0
    }

    pub fn saturating_add(self, o: Qty) -> Qty {
        Qty(self.0.saturating_add(o.0))
    }

    pub fn saturating_sub(self, o: Qty) -> Qty {
        Qty(self.0.saturating_sub(o.0))
    }
}

/// Below this free carry weight an agent counts as fully loaded. A numerical guard, not a tuning value.
pub const NO_ROOM: f64 = 1e-9;

/// A point in time or a duration, in game minutes.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize)]
pub struct Minutes(pub u64);

pub const HOUR: u64 = 60;
pub const DAY: u64 = 1_440;
pub const YEAR: u64 = 525_600;

macro_rules! id {
    ($name:ident, $inner:ty) => {
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
        pub struct $name(pub $inner);
        impl $name {
            pub fn index(self) -> usize {
                self.0 as usize
            }
        }
    };
}

id!(AgentId, u32);
id!(SourceId, u32);
id!(GoodId, u16);
id!(NeedId, u16);
id!(RecipeId, u16);
id!(ObjectId, u32);
id!(ObjectTypeId, u16);
