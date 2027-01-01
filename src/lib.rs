/*!
# YA-Rand: Yet Another Rand

Simple and fast pseudo and cryptographic random number generation.

## Performance considerations

The backing cryptographic RNG uses compile-time dispatch, so you'll only get the fastest
implementation available to the machine if rust knows what kind of machine to compile for.

Your best bet is to configure your global .cargo/config.toml with `rustflags = ["-C", "target-cpu=native"]`
beneath the `[target.<your target triple here>]` directive.

If you know the [x86 feature level] of the processor that will be executing your binaries,
it may be better to instead configure this directive at the crate level.

[x86 feature level]: https://en.wikipedia.org/wiki/X86-64#Microarchitecture_levels

## But why?

Because [`rand`] is very cool and extremely powerful, but kind of an enormous fucking pain in the ass
to use, and it's far too large and involved for someone who just needs to flip a coin once every few
loop iterations. But if you're doing some crazy black magic numerical sorcery, it almost certainly
has something you can use to complete your spell. Don't be afraid to go there if you need to.

Other crates, like [`fastrand`], [`tinyrand`], or [`oorandom`], fall somewhere between "I'm not sure I trust
the backing RNG" (state size is too small or the underlying algorithm is mid) and "this API is literally just
`rand` but far less powerful". I wanted something easy to use, but also fast and statistically robust.

So here we are.

[`fastrand`]: https://crates.io/crates/fastrand
[`oorandom`]: https://crates.io/crates/oorandom
[`rand`]: https://crates.io/crates/rand
[`tinyrand`]: https://crates.io/crates/tinyrand

## Usage

For your convenience, [`getrandom::Error`] is re-exported as `GetrandomError` at the crate root,
so you shouldn't need to have an explicit [`getrandom`] dependency.

Import the contents of the library and use [`ShiroRng::new`] to create new RNGs wherever
you need them. Then call whatever method you require on those instances. All methods available
are directly accessible through any generator instance via the dot operator, and are named
in a way that should make it easy to quickly identify what you need. See below for a few examples.

If you need cryptographic security, [`SecureRng::new`] will provide you with a [`SecureRng`] instance,
which is suitable for use in secure contexts.

"How do I access the thread-local RNG?" There isn't one, and unless Rust improves the performance and
ergonomics of the TLS implementation, there probably won't ever be. Create a local instance when and
where you need one and use it while you need it. If you need an RNG to stick around for a while, passing
it between functions or storing it in structs is a perfectly valid solution. If you're going to be generating
an absurd amount of random numbers up front for later retrieval, look into the `compare.rs` example and see
how I use `for_each_init` from [`rayon`]. It's far faster than using the TLS variants provided by other crates.

[`rayon`]: https://crates.io/crates/rayon

```
use ya_rand::*;

// **Correct** instantiation is very easy.
// Seeds a PRNG instance using operating system entropy,
// so you never have to worry about the quality of the
// initial state.
let mut rng = ShiroRng::new();

// Generate a random number with a given upper bound.
let max: u64 = 420;
let val = rng.u64_bound(max);
assert!(val < max);

// Generate a random number in a given range.
let min: i64 = -69;
let max: i64 = 69;
let val = rng.i64_range(min, max);
assert!(min <= val && val < max);

// Generate a random floating point value.
let val = rng.f64();
assert!(0.0 <= val && val < 1.0);

// Generate a random ascii digit: '0'..='9' as a char.
let digit = rng.ascii_digit();
assert!(digit.is_ascii_digit());

// Only available when the correct feature is enabled.
#[cfg(feature = "secure")]
{
    // Seeds a CRNG instance with OS entropy.
    let mut secure_rng = SecureRng::new();

    // We still have access to all the same methods...
    let val = secure_rng.f64();
    assert!(0.0 <= val && val < 1.0);

    // More feature requirements.
    #[cfg(feature = "alloc")]
    {
        use ya_rand::encoding::{Base16, Encoder};

        // ...but since the CRNG is secure, we also get some nice extras.
        // Here, we generate a string of random hexadecimal
        // characters (base 16), with the shortest length guaranteed
        // to be secure.
        let s = secure_rng.text::<Base16>(Base16::MIN_LEN);
        assert!(s.len() == Base16::MIN_LEN);
    }
}
```

## Features

- **std**: Enabled by default, but can be disabled for use in `no_std` environments. Enables normal/exponential
  distributions, error type conversions for getrandom, and the **alloc** feature.
- **alloc**: Enabled by default. Normally enabled through **std**, but can be enabled on its own for use in
  `no_std` environments that provide allocation primitives. Enables random generation of secure `String` values
  when using [`SecureRng`].
- **secure**: Enabled by default. Provides [`SecureRng`], which implements [SecureGenerator]. The backing generator
  is ChaCha with 10 rounds and a 64-bit counter.
- **inline**: Marks all [`Generator::u64`] implementations with `#[inline]`. Also inlines [`Generator::u32`]
  for [`Xoshiro128pp`]. Should generally increase runtime performance at the cost of binary size and compile time.
  You'll have to test your specific use case to determine if this feature is worth it for you; all the RNGs provided
  tend to be plenty fast without additional inlining.

## Generators

Your default choice should always be [`ShiroRng`], but there are other generators provided if you're feeling devious.

This crate primarily uses the [xoshiro] family for pseudo-random number generators. These generators are
very fast, of [very high statistical quality], and small. They aren't cryptographically secure,
but most users don't need their RNG to be secure, they just need it to be random and fast. The default
generator is xoshiro256++, which should provide a large enough period for most users. The xoshiro512++
generator is also provided in case you need a longer period (or you like larger numbers).

There is also xoshiro128++, which is provided for instances where the hardware doesn't support 64-bit integer
operations, such as embedded microprocessors. It's the recommended default for such devices.

[xoshiro]: https://prng.di.unimi.it/
[very high statistical quality]: https://vigna.di.unimi.it/ftp/papers/ScrambledLinear.pdf

Since version 2.0, [`RomuTrio`] and [`RomuQuad`] from the [romurand] family are also provided. These are non-linear
generators which can be ever-so-slightly faster than the xoshiro generators, particularly when the `inline`
feature is enabled. This comes at the cost of being ever-so-slightly less statistically robust than the xoshiro
generators. Is this worth it? It probably doesn't matter either way, but you're free to choose for yourself.

[romurand]: https://romu-random.org/

All generators produce a uniformly distributed u64* on each call, and the various methods used for transforming
those outputs into more usable forms are all high-quality and well-documented. Placing an upper bound
on these values uses [Lemire's method]. Both inclusive bounding and range-based bounding are applications
of this method, with a few intermediary steps to adjust the bound and apply shifts as needed.
This approach is unbiased and quite fast, but for very large bounds performance might degrade slightly,
since the algorithm may need to sample the underlying RNG multiple times to get an unbiased result.
But this is just a byproduct of how the underlying algorithm works, and isn't something you should ever be worried
about when using the aforementioned methods, since these resamples are few and far between for most bound valus.
If your bound happens to be a power of 2, always use [`Generator::u32_bits`] or [`Generator::u64_bits`], since they're
nothing more than a bit-shift of the original value provided by the RNG, and will always be as fast as possible.

*([`Xoshiro128pp`] produces u32's, and u32 methods should generally be preferred when using it. It can still produce
u64's, it'll just be slower, particularly on the 32-bit hardware it's most likely to be running on.)

Floating point values (besides the normal and exponential distributions) are uniformly distributed,
with all the possible outputs being equidistant within the given interval. They are **not** maximally dense;
if that's something you need, you'll have to generate those values yourself. This approach is very fast, and
endorsed by both [Lemire] and [Vigna] (the author of the RNGs used in this crate). The normal distribution
implementation uses the [Marsaglia polar method], returning pairs of independently sampled `f64` values.
Exponential variates are generated using [this approach].

[Lemire's method]: https://arxiv.org/abs/1805.10941
[Lemire]: https://lemire.me/blog/2017/02/28/how-many-floating-point-numbers-are-in-the-interval-01/
[Vigna]: https://prng.di.unimi.it/#id-fp
[Marsaglia polar method]: https://en.wikipedia.org/wiki/Marsaglia_polar_method
[this approach]: https://en.wikipedia.org/wiki/Exponential_distribution#Random_variate_generation

## Determinism

The PRNGs should all behave the same and provide the same output data streams given the same initial state,
except when going between 16/32-bit and 64-bit architectures.

But in practice you are very unlikely to encounter this difference, since the same heuristic that creates the minor
behavioral differences between different bit-width platforms also determines which generator acts as [`ShiroRng`],
which means that if you're sticking to the recommended default and using `ShiroRng` everywhere then different platforms
will already have different data streams as a byproduct of using the most efficient algorithm for the architecure.

That being said, it is recommended to avoid manually seeding generators and to not design your program in such a way
that you expect specific output from a source designed to produce output that appears unpredictable and random.
Unless you are absolutely certain this kind of behavior is what you want, you probably don't want it.

The CRNG doesn't support manual seeding and should be treated as a completely unpredictable source of data.

## Security

If you're in the market for secure random number generation, this crate provides a secure generator backed
by a highly optimized ChaCha10 implementation from the [`chachacha`] crate.
It functions identically to the other provided RNGs, but with added functionality that wouldn't be safe to
use on pseudo RNGs. 10 rounds? Wtf? Yes, 10 rounds. 8 is technically completely fine (read the [`Too Much Crypto`]
paper if you don't believe me), but many would argue that 12 is the only reasonable choice. These people are just
being pedantic for the sake of it, but I've opted to use 10 rounds as a reasonable middle ground.

The security guarantees made to the user are identical to those made by ChaCha as an algorithm. It is up
to you to determine if those guarantees meet the demands of your use case.

I reserve the right to change the backing implementation at any time to another CRNG which is at least as secure,
without changing the API or bumping the major/minor version number.

[`Too Much Crypto`]: https://eprint.iacr.org/2019/1492

## Safety

Generators are seeded using entropy from the underlying OS, and have the potential to fail during creation.
But in practice this is extraordinarily unlikely, and isn't something the end-user should ever worry about.
As an example, modern Windows versions (10 and newer) have a crypto subsystem that will never fail.

That being said, on the non-secure PRNGs this crate provides, there is internal work done to ensure initial RNG
states are high quality. In the tremendously unlikely case that this process fails, it will return a [`GetrandomError`].

## Embedded

On targets which don't already have a provided [`getrandom`] implementation, it is **required** to implement the [`custom-backend`]
feature, otherwise your program will fail to link. For something like an MCU, it is recommended to setup a task to provide the
RNG being seeded with the output of a TRNG peripheral.

[`custom-backend`]: https://github.com/rust-random/getrandom/tree/v0.4.4#custom-backend
*/

#![forbid(missing_docs)]
#![no_std]

#[cfg(feature = "alloc")]
extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

#[cfg(feature = "secure")]
pub use {rng::SecureGenerator, secure::SecureRng};

pub use getrandom::Error as GetrandomError;
pub use rng::{Generator, SeedableGenerator};
pub use romuquad::RomuQuad;
pub use romutrio::RomuTrio;
pub use xoshiro128pp::Xoshiro128pp;
pub use xoshiro256pp::Xoshiro256pp;
pub use xoshiro512pp::Xoshiro512pp;

#[cfg(all(feature = "alloc", feature = "secure"))]
pub mod encoding;

#[cfg(feature = "secure")]
mod secure;

mod rng;
mod romuquad;
mod romutrio;
mod util;
mod xoshiro128pp;
mod xoshiro256pp;
mod xoshiro512pp;

#[doc(hidden)]
mod private {
    #[doc(hidden)]
    pub trait Sealed {}
}

/// The recommended random number generator for all non-cryptographic purposes.
/// Unless you know that you need a cryptographically secure RNG (see [`SecureRng`]),
/// this should be the first thing you reach for.
///
/// If the target you're compiling for supports 64-bit integer math this is [`Xoshiro256pp`].
///
/// When the target doesn't support 64-bit integer math it's [`Xoshiro128pp`].
pub type ShiroRng = cfg_select! {
    any(target_pointer_width = "32", target_pointer_width = "16") => Xoshiro128pp,
    _ => Xoshiro256pp,
};

#[cfg(test)]
mod tests {
    use crate::*;

    #[cfg(feature = "alloc")]
    const ITERATIONS: usize = 12357;
    const ITERATIONS_LONG: usize = 1 << 24;

    #[cfg(feature = "alloc")]
    #[test]
    pub fn ascii_alphabetic() {
        let mut rng = ShiroRng::new();
        let mut vals = alloc::collections::BTreeSet::new();
        for _ in 0..ITERATIONS {
            let result = rng.ascii_alphabetic();
            assert!(result.is_ascii_alphabetic());
            vals.insert(result);
        }
        assert!(vals.len() == 52);
    }

    #[cfg(feature = "alloc")]
    #[test]
    pub fn ascii_uppercase() {
        let mut rng = ShiroRng::new();
        let mut vals = alloc::collections::BTreeSet::new();
        for _ in 0..ITERATIONS {
            let result = rng.ascii_uppercase();
            assert!(result.is_ascii_uppercase());
            vals.insert(result);
        }
        assert!(vals.len() == 26);
    }

    #[cfg(feature = "alloc")]
    #[test]
    pub fn ascii_lowercase() {
        let mut rng = ShiroRng::new();
        let mut vals = alloc::collections::BTreeSet::new();
        for _ in 0..ITERATIONS {
            let result = rng.ascii_lowercase();
            assert!(result.is_ascii_lowercase());
            vals.insert(result);
        }
        assert!(vals.len() == 26);
    }

    #[cfg(feature = "alloc")]
    #[test]
    pub fn ascii_alphanumeric() {
        let mut rng = ShiroRng::new();
        let mut vals = alloc::collections::BTreeSet::new();
        for _ in 0..ITERATIONS {
            let result = rng.ascii_alphanumeric();
            assert!(result.is_ascii_alphanumeric());
            vals.insert(result);
        }
        assert!(vals.len() == 62);
    }

    #[cfg(feature = "alloc")]
    #[test]
    pub fn ascii_digit() {
        let mut rng = ShiroRng::new();
        let mut vals = alloc::collections::BTreeSet::new();
        for _ in 0..ITERATIONS {
            let result = rng.ascii_digit();
            assert!(result.is_ascii_digit());
            vals.insert(result);
        }
        assert!(vals.len() == 10);
    }

    #[test]
    fn f64() {
        let mut rng = ShiroRng::new();
        for _ in 0..ITERATIONS_LONG {
            let val = rng.f64();
            assert!((0.0..1.0).contains(&val));
        }
    }

    #[test]
    fn f32() {
        let mut rng = ShiroRng::new();
        for _ in 0..ITERATIONS_LONG {
            let val = rng.f32();
            assert!((0.0..1.0).contains(&val));
        }
    }

    #[test]
    fn f64_nonzero() {
        let mut rng = ShiroRng::new();
        for _ in 0..ITERATIONS_LONG {
            let val = rng.f64_nonzero();
            assert!(0.0 < val && val <= 1.0);
        }
    }

    #[test]
    fn f32_nonzero() {
        let mut rng = ShiroRng::new();
        for _ in 0..ITERATIONS_LONG {
            let val = rng.f32_nonzero();
            assert!(0.0 < val && val <= 1.0);
        }
    }

    #[test]
    fn f64_wide() {
        let mut rng = ShiroRng::new();
        for _ in 0..ITERATIONS_LONG {
            let val = rng.f64_wide();
            assert!(val.abs() < 1.0);
        }
    }

    #[test]
    fn f32_wide() {
        let mut rng = ShiroRng::new();
        for _ in 0..ITERATIONS_LONG {
            let val = rng.f32_wide();
            assert!(val.abs() < 1.0);
        }
    }

    #[cfg(all(feature = "alloc", feature = "secure"))]
    #[test]
    fn text_base64() {
        test_text::<encoding::Base64>();
    }

    #[cfg(all(feature = "alloc", feature = "secure"))]
    #[test]
    fn text_base64_url() {
        test_text::<encoding::Base64Url>();
    }

    #[cfg(all(feature = "alloc", feature = "secure"))]
    #[test]
    fn text_base62() {
        test_text::<encoding::Base62>();
    }

    #[cfg(all(feature = "alloc", feature = "secure"))]
    #[test]
    fn text_base32() {
        test_text::<encoding::Base32>();
    }

    #[cfg(all(feature = "alloc", feature = "secure"))]
    #[test]
    fn text_base32_hex() {
        test_text::<encoding::Base32Hex>();
    }

    #[cfg(all(feature = "alloc", feature = "secure"))]
    #[test]
    fn text_base16() {
        test_text::<encoding::Base16>();
    }

    #[cfg(all(feature = "alloc", feature = "secure"))]
    fn test_text<E: encoding::Encoder>() {
        let mut rng = SecureRng::new();

        // Ensure that small lengths are being promoted.
        let len = rng.text::<E>(0).len();
        assert!(len == E::MIN_LEN);

        let s = rng.text::<E>(ITERATIONS);
        let distinct_bytes = s.bytes().collect::<alloc::collections::BTreeSet<_>>();
        let distinct_chars = s.chars().collect::<alloc::collections::BTreeSet<_>>();

        assert!(ITERATIONS == s.len());
        assert!(E::CHARSET.len() == distinct_bytes.len());
        assert!(E::CHARSET.len() == distinct_chars.len());

        let contains_all_values = E::CHARSET.iter().all(|c| distinct_bytes.contains(c));
        assert!(contains_all_values);

        // Yes I am being pedantic.
        let all_values_are_ascii = distinct_chars.iter().all(char::is_ascii);
        assert!(all_values_are_ascii);
    }
}
