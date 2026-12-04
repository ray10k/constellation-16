use std::fmt::Display;
use std::ops::{Add, AddAssign, BitAnd, Deref, DerefMut, Sub, SubAssign};

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Copy, Clone)]
pub struct Word(pub u16);

pub const ZERO: Word = Word(0);

impl Display for Word {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04x}", self.0)
    }
}

impl Deref for Word {
    type Target = u16;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Word {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<u16> for Word {
    fn from(value: u16) -> Self {
        Word(value)
    }
}

impl From<Word> for u16 {
    fn from(value: Word) -> Self {
        value.0
    }
}

impl BitAnd<u16> for Word {
    type Output = Self;

    fn bitand(self, rhs: u16) -> Self::Output {
        Self(self.0 & rhs)
    }
}

impl BitAnd<Word> for Word {
    type Output = Self;

    fn bitand(self, rhs: Word) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

impl AddAssign<u16> for Word {
    fn add_assign(&mut self, rhs: u16) {
        self.0 = self.0.wrapping_add(rhs);
    }
}

impl SubAssign<u16> for Word {
    fn sub_assign(&mut self, rhs: u16) {
        self.0 = self.0.wrapping_sub(rhs);
    }
}

impl Sub<u16> for Word {
    type Output = Self;

    fn sub(self, rhs: u16) -> Self::Output {
        Self(self.0.wrapping_sub(rhs))
    }
}
impl Add<u16> for Word {
    type Output = Self;

    fn add(self, rhs: u16) -> Self::Output {
        Self(self.0.wrapping_add(rhs))
    }
}

impl Default for Word {
    fn default() -> Self {
        Self(0)
    }
}

impl Word {
    /// Casts the current `Word` to a signed representation.
    pub fn to_signed(&self) -> i16 {
        self.0 as i16
    }

    pub fn to_usize(&self) -> usize {
        self.0 as usize
    }
}
