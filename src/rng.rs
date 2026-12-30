use crate::util;
use core::ptr;

#[cfg(feature = "alloc")]
use alloc::vec::Vec;
#[cfg(all(feature = "alloc", feature = "secure"))]
use {
    crate::encoding::Encoder,
    alloc::{string::String, vec},
};

const F64_MANT: u32 = f64::MANTISSA_DIGITS;
const F32_MANT: u32 = f32::MANTISSA_DIGITS;
const F64_MAX_PRECISE: i64 = 1 << F64_MANT;
const F32_MAX_PRECISE: i32 = 1 << F32_MANT;
const F64_DIVISOR: f64 = F64_MAX_PRECISE as f64;
const F32_DIVISOR: f32 = F32_MAX_PRECISE as f32;
pub const ALPHANUMERIC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

/// Trait for RNGs that provide cryptographically secure data.
#[cfg(feature = "secure")]
pub trait SecureGenerator: Generator {
    /// Fills `dst` with random data, which is safe to be used in cryptographic contexts.
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// let mut rng = new_rng_secure();
    /// let mut data = [0; 1738];
    /// rng.fill_bytes(&mut data);
    ///
    /// assert!(data.into_iter().any(|v| v != 0));
    /// ```
    fn fill_bytes(&mut self, dst: &mut [u8]);

    /// Fills `dst` with random data, which is safe to be used in cryptographic contexts.
    ///
    /// Differs from [`SecureGenerator::fill_bytes`] in that the underlying type of `dst`
    /// doesn't need to be any specific type, but there are constraints on what kind of type
    /// is safe to use (see safety comment).
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// let mut rng = new_rng_secure();
    /// let mut data = [0_u64; 69];
    /// // SAFETY: `data` is just a collection of bytes, and it has been fully initialized.
    /// unsafe { rng.fill_raw(&mut data) };
    ///
    /// assert!(data.into_iter().any(|v| v != 0));
    /// ```
    ///
    /// # Safety
    ///
    /// `T` must be valid as nothing more than a collection of bytes.
    #[inline]
    unsafe fn fill_raw<T>(&mut self, dst: &mut [T]) {
        // SAFETY: The caller has promised not to be a fucking dumbass.
        let dst_as_bytes = unsafe { util::as_bytes_mut(dst) };
        self.fill_bytes(dst_as_bytes);
    }

    /// Generates a random `String` with length `len`, using the provided
    /// `Encoder` to determine character set and minimum secure length. Because
    /// character sets can only contain valid ascii values, the length of the created
    /// `String` represents both the size of the `String` in bytes, and the
    /// amount of characters it contains.
    ///
    /// Values of `len` which are less than what would be considered secure for the
    /// `Encoder` being used will be silently promoted to the minimum secure length.
    ///
    /// All provided encoders are accessible via [`crate::encoding`].
    /// Users wishing to implement their own encoding scheme must do so
    /// through the [`Encoder`] trait.
    ///
    /// Originally inspired by golang's addition of [`rand.Text`] in release 1.24,
    /// but altered to be encoding/length generic and unbiased for non-trivial bases.
    ///
    /// [`rand.Text`]:
    /// https://cs.opensource.google/go/go/+/refs/tags/go1.24.0:src/crypto/rand/text.go
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    /// use ya_rand::encoding::Base16;
    ///
    /// const LEN: usize = 420;
    /// let mut rng = new_rng_secure();
    /// let hex_string = rng.text::<Base16>(LEN);
    ///
    /// assert!(hex_string.len() == LEN);
    /// assert!(hex_string.bytes().count() == LEN);
    /// assert!(hex_string.chars().count() == LEN);
    ///
    /// for c in hex_string.bytes() {
    ///     assert!(
    ///         (b'0' <= c && c <= b'9') ||
    ///         (b'A' <= c && c <= b'F')
    ///     );
    /// }
    /// ```
    #[cfg(feature = "alloc")]
    #[inline(never)]
    fn text<E: Encoder>(&mut self, len: usize) -> String {
        const BYTE_VALUES: usize = 1 << u8::BITS;

        // Force all values of the vector to be initialized to a
        // non-zero value. This guarantees all the allocated memory
        // will be page-faulted and can massively improve performance
        // when encoding long strings.
        let mut bytes = vec![u8::MAX; len.max(E::MIN_LEN)];

        if BYTE_VALUES.is_multiple_of(E::CHARSET.len()) {
            // Directly map each random u8 to a character in the set.
            // This approach is extremely efficient, but only produces
            // unbiased random sequences when the length of the current
            // `CHARSET` is divisible by the amount of possible u8 values,
            // which is why we need a fallback approach.
            self.fill_bytes(&mut bytes);
            for byte in &mut bytes {
                let random_index = *byte as usize;
                // If we're in this branch then the charset's length is a
                // power of two and this div should be optimized out.
                *byte = E::CHARSET[random_index % E::CHARSET.len()];
            }
        } else {
            // Alternative approach that's potentially **much** slower,
            // but always produces unbiased results.
            // The unwrap gets optimized out since rustc can see that
            // `E::CHARSET` has a non-zero length.
            bytes.fill_with(|| *self.choose(E::CHARSET).unwrap());
        }

        // SAFETY: All provided encoders only use ascii values, and
        // custom `Encoder` implementations agree to do the same when
        // implementing the trait.
        unsafe { String::from_utf8_unchecked(bytes) }
    }
}

/// Trait for RNGs that can be created from a user-provided seed.
pub trait SeedableGenerator: Generator + Default {
    /// Creates a generator from the output of an internal PRNG, which is itself seeded from `seed`.
    ///
    /// As a rule: unless you are **absolutely certain** that you need to manually
    /// seed a generator, you don't.
    ///
    /// If you have a scenario where you really do need a set seed, prefer using the
    /// `Default` implementation of the desired generator.
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// let mut rng1 = ShiroRng::new_with_seed(0);
    /// // Default initialization is just a shortcut for explicitly seeding with 0.
    /// let mut rng2 = ShiroRng::default();
    ///
    /// assert!(rng1 == rng2);
    ///
    /// let result1 = rng1.u64();
    /// let result2 = rng2.u64();
    ///
    /// // The rng's have identical state, so they should have identical output.
    /// assert!(result1 == result2);
    /// ```
    fn new_with_seed(seed: u64) -> Self;
}

/// Base trait that all RNGs must implement.
pub trait Generator: crate::private::Sealed + Sized {
    /// Creates a generator using randomness provided by the OS.
    ///
    /// Unlike [`Generator::new`], which will panic on failure, `try_new`
    /// propagates the error-handling responsibility to the user. But the probability
    /// of your operating system's RNG failing is absurdly low, and in the rare case that it
    /// does fail, that's not really an issue most users are going to be able to address.
    ///
    /// Stick to using [`crate::new_rng`], unless you really need a generator of a
    /// different type (you probably don't), then use `new` on your desired type.
    ///
    /// TODO: Document best practices for embedded RNG use.
    fn try_new() -> Result<Self, crate::GetrandomError>;

    /// Returns a uniformly distributed `u64` in the interval [0, 2<sup>64</sup>).
    fn u64(&mut self) -> u64;

    /// Creates a generator using randomness provided by the OS.
    ///
    /// It is recommended to use the top-level [`crate::new_rng`] instead
    /// of calling this function on a specific generator type.
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// // Recommended usage
    /// let mut rng1 = new_rng();
    /// // More explicit
    /// let mut rng2 = ShiroRng::new();
    /// // Even more explicit
    /// let mut rng3 = Xoshiro256pp::new();
    ///
    /// // Since these are all created using OS entropy, the odds of
    /// // their initial states colliding is vanishingly small.
    /// assert!(rng1 != rng2);
    /// assert!(rng1 != rng3);
    /// assert!(rng2 != rng3);
    /// ```
    ///
    /// # Safety
    ///
    /// This function will panic if your OS rng fails to provide enough entropy.
    /// But this is extremely unlikely, and unless you're working at the kernel level it's
    /// not something you should ever be concerned with.
    ///
    /// Since Windows 10 this function is infallible, thanks to modern Windows versions adopting
    /// a user-space cryptographic architecture that can't fail during runtime.
    ///
    /// TODO: Document best practices for embedded RNG use.
    #[inline]
    fn new() -> Self {
        Self::try_new().expect("retrieving random data from the operating system should never fail")
    }

    /// Returns a uniformly distributed `usize` in the interval \[0, `usize::MAX`\].
    #[inline]
    fn usize(&mut self) -> usize {
        if cfg!(target_pointer_width = "16") {
            self.u16() as usize
        } else if cfg!(target_pointer_width = "32") {
            self.u32() as usize
        } else if cfg!(target_pointer_width = "64") {
            self.u64() as usize
        } else {
            panic!("unsupported target pointer width")
        }
    }

    /// Returns a uniformly distributed `u32` in the interval [0, 2<sup>32</sup>).
    #[inline]
    fn u32(&mut self) -> u32 {
        // Can't use `u32_bits` or we do a little infinite recursion.
        self.u64_bits(u32::BITS) as u32
    }

    /// Returns a uniformly distributed `u16` in the interval [0, 2<sup>16</sup>).
    #[inline]
    fn u16(&mut self) -> u16 {
        self.u32_bits(u16::BITS) as u16
    }

    /// Returns a uniformly distributed `u8` in the interval [0, 2<sup>8</sup>).
    #[inline]
    fn u8(&mut self) -> u8 {
        self.u32_bits(u8::BITS) as u8
    }

    /// Returns a uniformly distributed `u64` in the interval [0, 2<sup>`bit_count`</sup>).
    ///
    /// The value of `bit_count` is clamped to 64.
    #[deprecated = "use `u64_bits` or `u32_bits` instead"]
    #[inline]
    fn bits(&mut self, bit_count: u32) -> u64 {
        self.u64_bits(bit_count)
    }

    /// Returns a uniformly distributed `u64` in the interval [0, 2<sup>`bit_count`</sup>).
    ///
    /// The value of `bit_count` is clamped to 64.
    #[inline]
    fn u64_bits(&mut self, bit_count: u32) -> u64 {
        // Need to use unbounded shift to correctly handle `bit_count` == 0.
        self.u64()
            .unbounded_shr(u64::BITS - bit_count.min(u64::BITS))
    }

    /// Returns a uniformly distributed `u32` in the interval [0, 2<sup>`bit_count`</sup>).
    ///
    /// The value of `bit_count` is clamped to 32.
    #[inline]
    fn u32_bits(&mut self, bit_count: u32) -> u32 {
        // Need to use unbounded shift to correctly handle `bit_count` == 0.
        self.u32()
            .unbounded_shr(u32::BITS - bit_count.min(u32::BITS))
    }

    /// Returns a uniformly distributed `usize` in the interval [0, 2<sup>`bit_count`</sup>).
    ///
    /// The value of `bit_count` is clamped to usize::BITS.
    #[inline]
    fn usize_bits(&mut self, bit_count: u32) -> usize {
        if cfg!(any(
            target_pointer_width = "16",
            target_pointer_width = "32"
        )) {
            // Don't have a native `u16_bits`, so this is needed to act
            // as an additional gate on the value of `bit_count`.
            #[cfg(target_pointer_width = "16")]
            let bit_count = bit_count.min(usize::BITS);

            self.u32_bits(bit_count) as usize
        } else if cfg!(target_pointer_width = "64") {
            self.u64_bits(bit_count) as usize
        } else {
            panic!("unsupported target pointer width")
        }
    }

    /// A simple coinflip, returning a `bool` that has a 50% chance of being true.
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// const ITERATIONS: u64 = 1 << 24;
    /// let mut rng = new_rng();
    /// let mut yes: u64 = 0;
    /// let mut no: u64 = 0;
    ///
    /// for _ in 0..ITERATIONS {
    ///     if rng.bool() {
    ///         yes += 1;
    ///     } else {
    ///         no += 1;
    ///     }
    /// }
    ///
    /// // We expect the difference to be within ~5%.
    /// let THRESHOLD: u64 = ITERATIONS / 20;
    ///
    /// assert!(yes.abs_diff(no) <= THRESHOLD);
    /// ```
    #[inline]
    fn bool(&mut self) -> bool {
        // Compiles to a single "shr 63" instruction.
        self.u32_bits(1) == 1
    }

    /// Returns a uniformly distributed `u64` in the interval [0, `max`).
    ///
    /// Using [`Generator::bits`] when `max` happens to be a power of 2
    /// will be significantly faster.
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// let mut rng = new_rng();
    ///
    /// // Special case: bound of 0 always returns 0.
    /// assert!(rng.bound(0) == 0);
    ///
    /// for i in 1..=2000 {
    ///     for _ in 0..(i * 2) {
    ///         assert!(rng.bound(i) < i);
    ///     }
    /// }
    /// ```
    #[deprecated = "use `u64_bound` or `u32_bound` instead"]
    #[inline]
    fn bound(&mut self, max: u64) -> u64 {
        self.u64_bound(max)
    }

    /// Returns a uniformly distributed `u64` in the interval [0, `max`).
    ///
    /// Using [`Generator::u64_bits`] when `max` happens to be a power of 2
    /// will be significantly faster.
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// let mut rng = new_rng();
    ///
    /// // Special case: bound of 0 always returns 0.
    /// assert!(rng.u64_bound(0) == 0);
    ///
    /// for i in 1..=2000 {
    ///     for _ in 0..(i * 2) {
    ///         assert!(rng.u64_bound(i) < i);
    ///     }
    /// }
    /// ```
    #[inline]
    fn u64_bound(&mut self, max: u64) -> u64 {
        // Lemire's nearly divisionless method: https://arxiv.org/abs/1805.10941.
        let (mut low, mut high) = self.u64().carrying_mul(max, 0);

        if low < max {
            // We don't necessarily care about the statistical odds of this path
            // being hit, but we know that it should be the slow path because
            // we're always going to be doing a division if we reach it.
            core::hint::cold_path();

            // The dreaded division.
            let threshold = max.wrapping_neg() % max;
            while low < threshold {
                (low, high) = self.u64().carrying_mul(max, 0);
            }
        }

        {
            let is_valid = (max != 0 && high < max) || high == 0;

            #[cfg(debug_assertions)]
            assert!(is_valid, "BUG: assertion should be unreachable");

            // SAFETY: `high` is the upper half of the 128-bit product `x * max`.
            // If max != 0, x < 2^64 implies high < max.
            // If max == 0, the product is zero, so high == 0.
            #[cfg(not(debug_assertions))]
            unsafe {
                core::hint::assert_unchecked(is_valid);
            }
        }

        high
    }

    /// Returns a uniformly distributed `u32` in the interval [0, `max`).
    ///
    /// Using [`Generator::u32_bits`] when `max` happens to be a power of 2
    /// will be significantly faster.
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// let mut rng = new_rng();
    ///
    /// // Special case: bound of 0 always returns 0.
    /// assert!(rng.u32_bound(0) == 0);
    ///
    /// for i in 1..=2000 {
    ///     for _ in 0..(i * 2) {
    ///         assert!(rng.u32_bound(i) < i);
    ///     }
    /// }
    /// ```
    #[inline]
    fn u32_bound(&mut self, max: u32) -> u32 {
        // Lemire's nearly divisionless method: https://arxiv.org/abs/1805.10941.
        let (mut low, mut high) = self.u32().carrying_mul(max, 0);

        if low < max {
            // We don't necessarily care about the statistical odds of this path
            // being hit, but we know that it should be the slow path because
            // we're always going to be doing a division if we reach it.
            core::hint::cold_path();

            // The dreaded division.
            let threshold = max.wrapping_neg() % max;
            while low < threshold {
                (low, high) = self.u32().carrying_mul(max, 0);
            }
        }

        {
            let is_valid = (max != 0 && high < max) || high == 0;

            #[cfg(debug_assertions)]
            assert!(is_valid, "BUG: assertion should be unreachable");

            // SAFETY: `high` is the upper half of the 64-bit product `x * max`.
            // If max != 0, x < 2^32 implies high < max.
            // If max == 0, the product is zero, so high == 0.
            #[cfg(not(debug_assertions))]
            unsafe {
                core::hint::assert_unchecked(is_valid);
            }
        }

        high
    }

    /// Returns a uniformly distributed `usize` in the interval [0, `max`).
    ///
    /// Using [`Generator::u64_bits`] or [`Generator::u32_bits`] when `max` happens
    /// to be a power of 2 will be significantly faster.
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// let mut rng = new_rng();
    ///
    /// // Special case: bound of 0 always returns 0.
    /// assert!(rng.usize_bound(0) == 0);
    ///
    /// for i in 1..=2000 {
    ///     for _ in 0..(i * 2) {
    ///         assert!(rng.usize_bound(i) < i);
    ///     }
    /// }
    /// ```
    #[inline]
    fn usize_bound(&mut self, max: usize) -> usize {
        if cfg!(any(
            target_pointer_width = "16",
            target_pointer_width = "32"
        )) {
            self.u32_bound(max as u32) as usize
        } else if cfg!(target_pointer_width = "64") {
            self.u64_bound(max as u64) as usize
        } else {
            panic!("unsupported target pointer width")
        }
    }

    /// Returns a uniformly distributed `u64` in the interval \[0, `max`\].
    ///
    /// It is required that `max` != `u64::MAX`.
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// let mut rng = new_rng();
    ///
    /// for i in 0..=2000 {
    ///     for _ in 0..(i * 2) {
    ///         assert!(rng.bound_inclusive(i) <= i);
    ///     }
    /// }
    /// ```
    #[deprecated = "use `u64_bound_inclusive` or `u32_bound_inclusive` instead"]
    #[inline]
    fn bound_inclusive(&mut self, max: u64) -> u64 {
        self.u64_bound_inclusive(max)
    }

    /// Returns a uniformly distributed `u64` in the interval \[0, `max`\].
    ///
    /// It is required that `max` != `u64::MAX`.
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// let mut rng = new_rng();
    ///
    /// for i in 0..=2000 {
    ///     for _ in 0..(i * 2) {
    ///         assert!(rng.u64_bound_inclusive(i) <= i);
    ///     }
    /// }
    /// ```
    #[inline]
    fn u64_bound_inclusive(&mut self, max: u64) -> u64 {
        self.u64_bound(max + 1)
    }

    /// Returns a uniformly distributed `u32` in the interval \[0, `max`\].
    ///
    /// It is required that `max` != `u32::MAX`.
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// let mut rng = new_rng();
    ///
    /// for i in 0..=2000 {
    ///     for _ in 0..(i * 2) {
    ///         assert!(rng.u32_bound_inclusive(i) <= i);
    ///     }
    /// }
    /// ```
    #[inline]
    fn u32_bound_inclusive(&mut self, max: u32) -> u32 {
        self.u32_bound(max + 1)
    }

    /// Returns a uniformly distributed `usize` in the interval \[0, `max`\].
    ///
    /// It is required that `max` != `usize::MAX`.
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// let mut rng = new_rng();
    ///
    /// for i in 0..=2000 {
    ///     for _ in 0..(i * 2) {
    ///         assert!(rng.usize_bound_inclusive(i) <= i);
    ///     }
    /// }
    /// ```
    #[inline]
    fn usize_bound_inclusive(&mut self, max: usize) -> usize {
        self.usize_bound(max + 1)
    }

    /// Returns a uniformly distributed `i64` in the interval [`min`, `max`)
    ///
    /// It is required that `min` < `max`.
    #[deprecated = "use `i64_range` or `i32_range` instead"]
    #[inline]
    fn range(&mut self, min: i64, max: i64) -> i64 {
        self.i64_range(min, max)
    }

    /// Returns a uniformly distributed `i64` in the interval [`min`, `max`)
    ///
    /// It is required that `min` < `max`.
    #[inline]
    fn i64_range(&mut self, min: i64, max: i64) -> i64 {
        // We've documented the required relationship between `min` and `max`,
        // but we want to tolerate the user doing stupid shit with them.
        let delta = max.abs_diff(min);
        min.wrapping_add(self.u64_bound(delta) as i64)
    }

    /// Returns a uniformly distributed `i32` in the interval [`min`, `max`)
    ///
    /// It is required that `min` < `max`.
    #[inline]
    fn i32_range(&mut self, min: i32, max: i32) -> i32 {
        // We've documented the required relationship between `min` and `max`,
        // but we want to tolerate the user doing stupid shit with them.
        let delta = max.abs_diff(min);
        min.wrapping_add(self.u32_bound(delta) as i32)
    }

    /// Returns a uniformly distributed `i64` in the interval \[`min`, `max`\]
    ///
    /// It is required that `min` <= `max` and `max` != `i64::MAX`.
    #[deprecated = "use `i64_range_inclusive` or `i32_range_inclusive` instead"]
    #[inline]
    fn range_inclusive(&mut self, min: i64, max: i64) -> i64 {
        self.i64_range_inclusive(min, max)
    }

    /// Returns a uniformly distributed `i64` in the interval \[`min`, `max`\]
    ///
    /// It is required that `min` <= `max` and `max` != `i64::MAX`.
    #[inline]
    fn i64_range_inclusive(&mut self, min: i64, max: i64) -> i64 {
        self.i64_range(min, max + 1)
    }

    /// Returns a uniformly distributed `i32` in the interval \[`min`, `max`\]
    ///
    /// It is required that `min` <= `max` and `max` != `i32::MAX`.
    #[inline]
    fn i32_range_inclusive(&mut self, min: i32, max: i32) -> i32 {
        self.i32_range(min, max + 1)
    }

    /// Returns a uniformly distributed `f64` in the interval [0.0, 1.0).
    #[inline]
    fn f64(&mut self) -> f64 {
        self.u64_bits(F64_MANT) as f64 / F64_DIVISOR
    }

    /// Returns a uniformly distributed `f32` in the interval [0.0, 1.0).
    #[inline]
    fn f32(&mut self) -> f32 {
        self.u32_bits(F32_MANT) as f32 / F32_DIVISOR
    }

    /// Returns a uniformly distributed `f64` in the interval (0.0, 1.0].
    #[inline]
    fn f64_nonzero(&mut self) -> f64 {
        // Interval of (0, 2^53]
        let nonzero = self.u64_bits(F64_MANT) + 1;
        nonzero as f64 / F64_DIVISOR
    }

    /// Returns a uniformly distributed `f32` in the interval (0.0, 1.0].
    #[inline]
    fn f32_nonzero(&mut self) -> f32 {
        // Interval of (0, 2^24]
        let nonzero = self.u32_bits(F32_MANT) + 1;
        nonzero as f32 / F32_DIVISOR
    }

    /// Returns a uniformly distributed `f64` in the interval (-1.0, 1.0).
    #[inline]
    fn f64_wide(&mut self) -> f64 {
        // This approach is faster than using Generator::i64_range.
        const BITS: u32 = F64_MANT + 1;
        const OFFSET: i64 = F64_MAX_PRECISE;
        let mut x: i64;
        loop {
            // Start with an interval of [0, 2^54)
            x = self.u64_bits(BITS) as i64;
            // Interval is now (0, 2^54)
            if x != 0 {
                break;
            }
            core::hint::cold_path();
        }
        // Shift interval to (-2^53, 2^53)
        x -= OFFSET;
        x as f64 / F64_DIVISOR
    }

    /// Returns a uniformly distributed `f32` in the interval (-1.0, 1.0).
    #[inline]
    fn f32_wide(&mut self) -> f32 {
        // This approach is faster than using Generator::i32_range.
        const BITS: u32 = F32_MANT + 1;
        const OFFSET: i32 = F32_MAX_PRECISE;
        let mut x: i32;
        loop {
            // Start with an interval of [0, 2^25)
            x = self.u32_bits(BITS) as i32;
            // Interval is now (0, 2^25)
            if x != 0 {
                break;
            }
            core::hint::cold_path();
        }
        // Shift interval to (-2^24, 2^24)
        x -= OFFSET;
        x as f32 / F32_DIVISOR
    }

    /// Returns two independent and normally distributed `f64` values with
    /// a `mean` of `0.0` and a `stddev` of `1.0`.
    #[cfg(feature = "std")]
    fn f64_normal(&mut self) -> (f64, f64) {
        // Marsaglia polar method.
        // TLDR: It projects a point within the unit
        // circle onto the unit radius.
        let mut x: f64;
        let mut y: f64;
        let mut s: f64;
        loop {
            x = self.f64_wide();
            y = self.f64_wide();
            s = (x * x) + (y * y);
            // Reroll if `s` does not lie **within** the unit circle.
            if s < 1.0 && s != 0.0 {
                break;
            }
        }
        let t = (2.0 * s.ln().abs() / s).sqrt();
        (x * t, y * t)
    }

    /// Returns two independent and normally distributed `f64` values with
    /// user-defined `mean` and `stddev`.
    ///
    /// It is required that both `mean` and `stddev` are finite values,
    /// and that `stddev.abs()` != `0.0`.
    #[cfg(feature = "std")]
    #[inline]
    fn f64_normal_distribution(&mut self, mean: f64, stddev: f64) -> (f64, f64) {
        let (x, y) = self.f64_normal();
        let x_adjusted = x.mul_add(stddev, mean);
        let y_adjusted = y.mul_add(stddev, mean);
        (x_adjusted, y_adjusted)
    }

    /// Returns an exponentially distributed `f64` with a `lambda` of `1.0`.
    #[cfg(feature = "std")]
    #[inline]
    fn f64_exponential(&mut self) -> f64 {
        // Using `abs` instead of negating the result of `ln` to
        // eliminate the possibility of ever returning -0.0.
        self.f64_nonzero().ln().abs()
    }

    /// Returns an exponentially distributed `f64` with user-defined `lambda`.
    ///
    /// It is required that `lambda` is finite and > `0.0`.
    #[cfg(feature = "std")]
    #[inline]
    fn f64_exponential_lambda(&mut self, lambda: f64) -> f64 {
        self.f64_exponential() / lambda
    }

    /// Returns a randomly chosen item from the iterator of `collection`.
    ///
    /// Returns `None` when the length of the iterator is zero.
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// const SIZE: usize = 1738;
    /// let mut rng = new_rng();
    /// let mut v = [0; SIZE];
    /// for i in 0..SIZE {
    ///     v[i] = i;
    /// }
    ///
    /// let (top, bottom) = v.split_at(v.len() / 2);
    ///
    /// // Sanity check.
    /// let random_item = rng.choose(&v).expect("vector `v` is not empty");
    /// assert!(v.contains(random_item) == true);
    ///
    /// // Choose `random_item` from the top half of the array.
    /// let random_item = rng.choose(top).expect("still not empty");
    /// assert!(top.contains(random_item) == true);
    ///
    /// // We're looking in the bottom half so we won't find the
    /// // `random_item` from the top half.
    /// assert!(bottom.contains(random_item) == false);
    /// ```
    #[inline]
    fn choose<C>(&mut self, collection: C) -> Option<C::Item>
    where
        C: IntoIterator,
        C::IntoIter: ExactSizeIterator,
    {
        let mut iter = collection.into_iter();
        let max = iter.len();
        let n = self.usize_bound(max);
        iter.nth(n)
    }

    /// Returns a randomly selected ASCII character from the pool of:
    ///
    /// `'A'..='Z'`, and `'a'..='z'`
    #[inline]
    fn ascii_alphabetic(&mut self) -> char {
        *self.choose(&ALPHANUMERIC[..52]).unwrap() as char
    }

    /// Returns a randomly selected ASCII character from the pool of:
    ///
    /// `'A'..='Z'`
    #[inline]
    fn ascii_uppercase(&mut self) -> char {
        *self.choose(&ALPHANUMERIC[..26]).unwrap() as char
    }

    /// Returns a randomly selected ASCII character from the pool of:
    ///
    /// `'a'..='z'`
    #[inline]
    fn ascii_lowercase(&mut self) -> char {
        *self.choose(&ALPHANUMERIC[26..52]).unwrap() as char
    }

    /// Returns a randomly selected ASCII character from the pool of:
    ///
    /// `'A'..='Z'`, `'a'..='z'`, and `'0'..='9'`
    #[inline]
    fn ascii_alphanumeric(&mut self) -> char {
        *self.choose(ALPHANUMERIC).unwrap() as char
    }

    /// Returns a randomly selected ASCII character from the pool of:
    ///
    /// `'0'..='9'`
    #[inline]
    fn ascii_digit(&mut self) -> char {
        *self.choose(&ALPHANUMERIC[52..]).unwrap() as char
    }

    /// Performs a Fisher-Yates shuffle on the contents of `slice`.
    ///
    /// This implementation is the modern variant introduced by
    /// Richard Durstenfeld. It is in-place and O(n).
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// let mut rng = new_rng();
    /// let mut data = [0; 1738];
    /// for i in 0..data.len() {
    ///     data[i] = i;
    /// }
    ///
    /// assert!(data.is_sorted() == true);
    ///
    /// rng.shuffle(&mut data);
    ///
    /// assert!(data.is_sorted() == false);
    /// ```
    #[inline(never)]
    fn shuffle<T>(&mut self, slice: &mut [T]) {
        let slice_ptr = slice.as_mut_ptr();
        for i in (1..slice.len()).rev() {
            let j = self.usize_bound_inclusive(i);
            // SAFETY: Index 'i' will always be in bounds because it's
            // bounded by slice length; index 'j' will always be
            // in bounds because it's bounded by 'i'.
            unsafe {
                ptr::swap(slice_ptr.add(i), slice_ptr.add(j));
            }
        }
    }

    /// Clones `slice` into a new `Vec`, calls [`Generator::shuffle`]
    /// on it, and returns the result.
    #[cfg(feature = "alloc")]
    #[inline]
    fn shuffle_cloned<T: Clone>(&mut self, slice: &[T]) -> Vec<T> {
        let mut v = slice.to_vec();
        self.shuffle(&mut v);
        v
    }
}
