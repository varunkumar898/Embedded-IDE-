//! Exact integer nanometre units, 2D coordinates, and millidegree angles.
//!
//! All geometry in `eda-model` is stored as integer nanometres (`Nm(i64)`)
//! so coordinate comparisons, hashing, and serialization never suffer from
//! floating-point drift.

use serde::{Deserialize, Serialize};
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

pub const NM_PER_UM: i64 = 1_000;
pub const NM_PER_MM: i64 = 1_000_000;
pub const NM_PER_MIL: i64 = 25_400;
pub const NM_PER_INCH: i64 = 25_400_000;

/// Length or coordinate in integer nanometres.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Nm(pub i64);

impl Nm {
    pub const ZERO: Self = Self(0);

    #[inline]
    pub const fn from_nm(nm: i64) -> Self {
        Self(nm)
    }

    #[inline]
    pub const fn from_um(um: i64) -> Self {
        Self(um.saturating_mul(NM_PER_UM))
    }

    #[inline]
    pub fn from_mm(mm: f64) -> Self {
        Self((mm * NM_PER_MM as f64).round() as i64)
    }

    #[inline]
    pub fn to_mm(self) -> f64 {
        self.0 as f64 / NM_PER_MM as f64
    }

    #[inline]
    pub fn from_mils(mils: f64) -> Self {
        Self((mils * NM_PER_MIL as f64).round() as i64)
    }

    #[inline]
    pub fn to_mils(self) -> f64 {
        self.0 as f64 / NM_PER_MIL as f64
    }

    #[inline]
    pub const fn abs(self) -> Self {
        Self(self.0.saturating_abs())
    }

    #[inline]
    pub const fn raw(self) -> i64 {
        self.0
    }
}

impl Add for Nm {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self::Output {
        Self(self.0.saturating_add(rhs.0))
    }
}

impl AddAssign for Nm {
    #[inline]
    fn add_assign(&mut self, rhs: Self) {
        self.0 = self.0.saturating_add(rhs.0);
    }
}

impl Sub for Nm {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self::Output {
        Self(self.0.saturating_sub(rhs.0))
    }
}

impl SubAssign for Nm {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        self.0 = self.0.saturating_sub(rhs.0);
    }
}

impl Neg for Nm {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self::Output {
        Self(self.0.saturating_neg())
    }
}

impl Mul<i64> for Nm {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: i64) -> Self::Output {
        Self(self.0.saturating_mul(rhs))
    }
}

impl Div<i64> for Nm {
    type Output = Self;
    #[inline]
    fn div(self, rhs: i64) -> Self::Output {
        Self(self.0 / rhs)
    }
}

/// Exact 2D point in integer nanometres.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct PointNm {
    pub x: Nm,
    pub y: Nm,
}

impl PointNm {
    pub const ZERO: Self = Self {
        x: Nm::ZERO,
        y: Nm::ZERO,
    };

    #[inline]
    pub const fn new(x: Nm, y: Nm) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn from_mm(x_mm: f64, y_mm: f64) -> Self {
        Self {
            x: Nm::from_mm(x_mm),
            y: Nm::from_mm(y_mm),
        }
    }

    #[inline]
    pub fn to_mm(self) -> (f64, f64) {
        (self.x.to_mm(), self.y.to_mm())
    }

    /// Exact squared Euclidean distance in nm^2 without floating-point rounding.
    #[inline]
    pub fn distance_sq_i128(self, other: Self) -> i128 {
        let dx = (self.x.0 as i128) - (other.x.0 as i128);
        let dy = (self.y.0 as i128) - (other.y.0 as i128);
        dx * dx + dy * dy
    }
}

/// Axis-aligned bounding rectangle in integer nanometres.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct RectNm {
    pub min: PointNm,
    pub max: PointNm,
}

impl RectNm {
    pub fn from_center_size(center: PointNm, width: Nm, height: Nm) -> Self {
        let hw = Nm(width.0 / 2);
        let hh = Nm(height.0 / 2);
        Self {
            min: PointNm::new(center.x - hw, center.y - hh),
            max: PointNm::new(center.x + hw, center.y + hh),
        }
    }
}

/// Angle in millidegrees (0..360_000), stored as exact integer.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct AngleMillideg(pub i32);

impl AngleMillideg {
    pub const ZERO: Self = Self(0);

    pub fn from_deg(deg: f64) -> Self {
        let mdeg = (deg * 1000.0).round() as i64;
        let norm = mdeg.rem_euclid(360_000) as i32;
        Self(norm)
    }

    pub fn to_deg(self) -> f64 {
        self.0 as f64 / 1000.0
    }
}
