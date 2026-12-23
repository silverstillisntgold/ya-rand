use crate::{
    rng::{Generator, SeedableGenerator},
    util,
};

/// Rust implementation of the xoshiro128++ PRNG.
///
/// This generator is very fast, high-quality, and small,
/// but not cryptographically secure.
///
/// This generator should only be used on devices which don't support 64-bit
/// integer math, like microcontrollers and similar embedded devices.
///
/// See crate-level documentation for Romu vs. Xoshiro discussion.
///
/// More information can be found at: <https://prng.di.unimi.it/>.
#[derive(Debug, PartialEq, Eq)]
pub struct Xoshiro128pp {
    state: [u32; 4],
}

impl Default for Xoshiro128pp {
    fn default() -> Self {
        Self::new_with_seed(0)
    }
}

impl SeedableGenerator for Xoshiro128pp {
    fn new_with_seed(seed: u64) -> Self {
        let state: [u64; 2] = util::state_from_seed(seed);
        let state: [u32; 4] = unsafe { core::mem::transmute(state) };
        Self { state }
    }
}

impl Generator for Xoshiro128pp {
    fn try_new() -> Result<Self, crate::GetrandomError> {
        let state: [u64; 2] = util::state_from_entropy()?;
        let state: [u32; 4] = unsafe { core::mem::transmute(state) };
        Ok(Self { state })
    }

    #[inline]
    fn u64(&mut self) -> u64 {
        // Not sure if there's a better way to do this, but if the user
        // has chosen xoshiro128pp then they shouldn't be using u64
        // operations at all so they're just fucking around and probably
        // are about to find out. Type shit.
        let high = self.u32() as u64;
        let low = self.u32() as u64;
        (high << u32::BITS) | low
    }

    #[cfg_attr(feature = "inline", inline)]
    fn u32(&mut self) -> u32 {
        let result = self.state[0]
            .wrapping_add(self.state[3])
            .rotate_left(7)
            .wrapping_add(self.state[0]);
        let tmp = self.state[1] << 9;

        self.state[2] ^= self.state[0];
        self.state[3] ^= self.state[1];
        self.state[1] ^= self.state[2];
        self.state[0] ^= self.state[3];

        self.state[2] ^= tmp;
        self.state[3] = self.state[3].rotate_left(11);

        result
    }
}
