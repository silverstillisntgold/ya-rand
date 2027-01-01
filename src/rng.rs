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
    /// let mut rng = SecureRng::new();
    ///
    /// let mut data = [0_u8; 1738];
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
    /// let mut rng = SecureRng::new();
    ///
    /// let mut data = [0_u64; 69];
    /// // SAFETY: `data` is an unpadded collection of bytes, and it has been fully initialized.
    /// unsafe { rng.fill_raw(&mut data) };
    ///
    /// assert!(data.into_iter().any(|v| v != 0));
    /// ```
    ///
    /// # Safety
    ///
    /// `T` must be valid as nothing more than a collection of bytes.
    /// It must contain no padding, all of it's possible bit patterns must be
    /// valid, and all members of `dst` must be fully initialized.
    #[inline]
    unsafe fn fill_raw<T>(&mut self, dst: &mut [T]) {
        // SAFETY: The caller has promised not to be a fucking dumbass.
        let dst_as_bytes = unsafe { crate::util::as_bytes_mut(dst) };
        self.fill_bytes(dst_as_bytes);
    }

    /// Generates a random `String` with length `len`, using the provided
    /// `Encoder` to determine character set and minimum secure length. Because
    /// character sets can only contain valid ascii values, the length of the created
    /// `String` represents both the size of the `String` in bytes, and the
    /// amount of characters it contains.
    ///
    /// Note that the generated strings are intended to be used as random tokens.
    /// They are not created in such a way that they can later be decoded into their
    /// source bytestream.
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
    ///
    /// let mut rng = SecureRng::new();
    ///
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
    fn text<E: crate::encoding::Encoder>(&mut self, len: usize) -> alloc::string::String {
        const BYTE_VALUES: usize = 1 << u8::BITS;

        // Force all values of the vector to be initialized to a
        // non-zero value. This guarantees all the allocated memory
        // will be page-faulted and can massively improve performance
        // when encoding long strings.
        let mut bytes = alloc::vec![u8::MAX; len.max(E::MIN_LEN)];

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
        unsafe { alloc::string::String::from_utf8_unchecked(bytes) }
    }
}

/// Trait for RNGs that can be created from a user-provided seed.
pub trait SeedableGenerator: Default + Generator {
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
    /// let mut rng2 = ShiroRng::default();
    ///
    /// // Default initialization is just a shortcut for explicitly seeding with 0.
    /// assert!(rng1 == rng2);
    ///
    /// let result1 = rng1.u64();
    /// let result2 = rng2.u64();
    ///
    /// // The RNGs have identical state, so they will have identical output.
    /// assert!(result1 == result2);
    /// ```
    fn new_with_seed(seed: u64) -> Self;
}

/// Core trait that all RNGs implement.
pub trait Generator: crate::private::Sealed + Sized {
    /// Creates a generator using randomness provided by the OS.
    ///
    /// Unlike [`Generator::new`], which will panic on failure, `try_new` propagates the
    /// error-handling responsibility to the user. But the probability of your operating
    /// system's RNG failing is absurdly low, and in the rare case that it does fail,
    /// that's not really an issue most users are going to be able to address.
    ///
    /// # Embedded
    ///
    /// On embedded devices, which generally run with no-std, it's recommended to use this
    /// method instead of `new`, and manually handle potential initialization failures.
    fn try_new() -> Result<Self, crate::GetrandomError>;

    /// Returns a uniformly distributed `u64` in the interval [0, 2<sup>64</sup>).
    fn u64(&mut self) -> u64;

    /// Creates a generator using randomness provided by the OS.
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// let mut rng1 = ShiroRng::new();
    /// let mut rng2 = ShiroRng::new();
    ///
    /// // Since these are created using OS entropy, the odds of
    /// // their initial states colliding is vanishingly small.
    /// assert!(rng1 != rng2);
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
    /// # Embedded
    ///
    /// On embedded devices, it's recommended to instead use [`Generator::try_new`],
    /// manually handling any errors that might occur during initialization.
    #[inline]
    fn new() -> Self {
        Self::try_new().expect("retrieving random data from the operating system should never fail")
    }

    /// Returns a uniformly distributed `u32` in the interval [0, 2<sup>32</sup>).
    #[inline]
    fn u32(&mut self) -> u32 {
        // Don't use `u32_bits` or we fall into infinite recursion hell LOL.
        // This method is overridden in the generator that outputs 32-bit integers.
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

    /// A simple coinflip, returning a `bool` that has a 50% chance of being true.
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// const ITERATIONS: u64 = 1 << 24;
    ///
    /// let mut rng = ShiroRng::new();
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
        // Should compile down to a single instruction.
        self.u32_bits(1) == 1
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
    /// let mut rng = ShiroRng::new();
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

            if cfg!(debug_assertions) {
                assert!(is_valid, "BUG: assertion should be unreachable");
            } else {
                // SAFETY: `high` is the upper half of the 128-bit product `x * max`.
                // If max != 0, x < 2^64 implies high < max.
                // If max == 0, the product is zero, so high == 0.
                unsafe {
                    core::hint::assert_unchecked(is_valid);
                }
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
    /// let mut rng = ShiroRng::new();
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

            if cfg!(debug_assertions) {
                assert!(is_valid, "BUG: assertion should be unreachable");
            } else {
                // SAFETY: `high` is the upper half of the 64-bit product `x * max`.
                // If max != 0, x < 2^32 implies high < max.
                // If max == 0, the product is zero, so high == 0.
                unsafe {
                    core::hint::assert_unchecked(is_valid);
                }
            }
        }

        high
    }

    /// Returns a uniformly distributed `u64` in the interval \[0, `max`\].
    ///
    /// It is required that `max` != [`u64::MAX`].
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// let mut rng = ShiroRng::new();
    ///
    /// for i in 0..=2000 {
    ///     for _ in 0..(i * 2) {
    ///         assert!(rng.u64_bound_inclusive(i) <= i);
    ///     }
    /// }
    /// ```
    #[inline]
    fn u64_bound_inclusive(&mut self, max: u64) -> u64 {
        debug_assert!(max != u64::MAX);

        self.u64_bound(max + 1)
    }

    /// Returns a uniformly distributed `u32` in the interval \[0, `max`\].
    ///
    /// It is required that `max` != [`u32::MAX`].
    ///
    /// # Examples
    ///
    /// ```
    /// use ya_rand::*;
    ///
    /// let mut rng = ShiroRng::new();
    ///
    /// for i in 0..=2000 {
    ///     for _ in 0..(i * 2) {
    ///         assert!(rng.u32_bound_inclusive(i) <= i);
    ///     }
    /// }
    /// ```
    #[inline]
    fn u32_bound_inclusive(&mut self, max: u32) -> u32 {
        debug_assert!(max != u32::MAX);

        self.u32_bound(max + 1)
    }

    /// Returns a uniformly distributed `i64` in the interval [`min`, `max`)
    ///
    /// It is required that `min` < `max`.
    #[inline]
    fn i64_range(&mut self, min: i64, max: i64) -> i64 {
        debug_assert!(min < max);

        let delta = max.abs_diff(min);
        let range = self.u64_bound(delta) as i64;
        min.wrapping_add(range)
    }

    /// Returns a uniformly distributed `i32` in the interval [`min`, `max`)
    ///
    /// It is required that `min` < `max`.
    #[inline]
    fn i32_range(&mut self, min: i32, max: i32) -> i32 {
        debug_assert!(min < max);

        let delta = max.abs_diff(min);
        let range = self.u32_bound(delta) as i32;
        min.wrapping_add(range)
    }

    /// Returns a uniformly distributed `i64` in the interval \[`min`, `max`\]
    ///
    /// It is required that `min` <= `max` and `max` != [`i64::MAX`].
    #[inline]
    fn i64_range_inclusive(&mut self, min: i64, max: i64) -> i64 {
        // Redundant but more descriptive for debugging.
        debug_assert!(min <= max);
        debug_assert!(max != i64::MAX);

        self.i64_range(min, max + 1)
    }

    /// Returns a uniformly distributed `i32` in the interval \[`min`, `max`\]
    ///
    /// It is required that `min` <= `max` and `max` != [`i32::MAX`].
    #[inline]
    fn i32_range_inclusive(&mut self, min: i32, max: i32) -> i32 {
        // Redundant but more descriptive for debugging.
        debug_assert!(min <= max);
        debug_assert!(max != i32::MAX);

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
        // TLDR: It projects a point within the unit circle onto the unit radius.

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
        debug_assert!(mean.is_finite());
        debug_assert!(stddev.is_finite());
        debug_assert!(stddev.abs() != 0.0);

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
        debug_assert!(lambda.is_finite());
        debug_assert!(lambda > 0.0);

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
    ///
    /// let mut rng = ShiroRng::new();
    ///
    /// let mut v = [0; SIZE];
    /// for i in 0..SIZE {
    ///     v[i] = i;
    /// }
    /// let mid = v.len() / 2;
    /// let (top, bottom) = v.split_at(mid);
    ///
    /// // Sanity check.
    /// assert!(rng.choose(&v).is_some());
    ///
    /// // Choose a random item from the top half of the array.
    /// let from_top = rng.choose(top).unwrap();
    /// assert!(top.contains(from_top) == true);
    ///
    /// // We're looking in the bottom half so we won't find `from_top`.
    /// assert!(bottom.contains(from_top) == false);
    /// ```
    #[inline]
    fn choose<C>(&mut self, collection: C) -> Option<C::Item>
    where
        C: IntoIterator,
        C::IntoIter: ExactSizeIterator,
    {
        let mut iter = collection.into_iter();
        let max = iter.len();

        // Correct branch should be chosen at compile time.
        let n = if usize::BITS <= u32::BITS {
            self.u32_bound(max as u32) as usize
        } else {
            self.u64_bound(max as u64) as usize
        };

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
    /// let mut rng = ShiroRng::new();
    ///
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
        // Calling this method with ZSTs is a no-op.
        if size_of::<T>() == 0 {
            return;
        }

        // Retrieve the slice's length **before** we acquire a mutable pointer.
        let len = slice.len();
        let slice_ptr = slice.as_mut_ptr();

        for i in (1..len).rev() {
            // Correct branch should be chosen at compile time.
            let j = if usize::BITS <= u32::BITS {
                self.u32_bound_inclusive(i as u32) as usize
            } else {
                self.u64_bound_inclusive(i as u64) as usize
            };

            // SAFETY: Index 'i' will always be in bounds because it's
            // bounded by slice length; index 'j' will always be
            // in bounds because it's bounded by 'i'.
            // The `Generator` trait is sealed, so we know the user can't
            // override any internal details and do some stupid shit that
            // would cause this operation to become an OOB problem.
            unsafe {
                core::ptr::swap(slice_ptr.add(i), slice_ptr.add(j));
            }
        }
    }
}
