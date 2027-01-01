use crate::rng::{Generator, SecureGenerator};
use chachacha::{BATCH_BYTES, ChaChaDjb};
use core::fmt;

/// ChaCha with 10 rounds, a 64-bit counter, and a 64-bit nonce.
type ChaCha = ChaChaDjb<10>;

#[repr(C)]
union Buffer {
    u8: [u8; BATCH_BYTES],
    u64: [u64; BATCH_BYTES / size_of::<u64>()],
}

impl Buffer {
    #[inline]
    fn u64_get(&self, index: usize) -> u64 {
        unsafe { self.u64[index] }
    }

    #[inline]
    fn u64_len(&self) -> usize {
        unsafe { self.u64.len() }
    }

    #[inline]
    fn u8_mut(&mut self) -> &mut [u8; BATCH_BYTES] {
        unsafe { &mut self.u8 }
    }
}

/// A cryptographically secure random number generator.
///
/// The current implementation uses ChaCha with 10 rounds and a 64-bit counter.
/// This allows for 1 ZiB (2<sup>70</sup> bytes) of output before repeating.
/// That's more than 147 **quintillion** calls to [`SecureRng::u64`].
///
/// On embedded devices this generator will be **very** slow. If you need cryptographic security
/// in such an environment then I recommend testing the performance against the TRNG peripheral
/// of your MCU to determine which is more performant for your use case.
///
/// # **WARNING**
///
/// DON'T YOU DARE FORK A PROCESS TO CLONE A [`SecureRng`] INSTANCE!!
/// ALWAYS MAKE A NEW INSTANCE FOR EACH FORK OR THREAD!!
pub struct SecureRng {
    buffer: Buffer,
    rng: ChaCha,
    index: usize,
}

impl crate::private::Sealed for SecureRng {}

impl fmt::Debug for SecureRng {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("all `SecureRng` fields are private")
    }
}

impl SecureGenerator for SecureRng {
    #[inline]
    fn fill_bytes(&mut self, dst: &mut [u8]) {
        // The `chachacha` crate provides a thoroughly tested
        // and extremely fast fill implementation.
        self.rng.fill(dst);
    }
}

impl Generator for SecureRng {
    fn try_new() -> Result<Self, crate::GetrandomError> {
        // We want to randomize **all** bits of the matrix, even the counter.
        let mut state = [0; _];
        getrandom::fill(&mut state)?;

        let mut buffer = Buffer { u8: [0; _] };
        let mut rng = ChaCha::from_bytes(state);
        rng.fill_exact(buffer.u8_mut());
        let index = 0;

        Ok(Self { buffer, rng, index })
    }

    #[cfg_attr(feature = "inline", inline)]
    fn u64(&mut self) -> u64 {
        if self.index >= self.buffer.u64_len() {
            // This branch only occurs when `self.buffer` has
            // been exhausted: once after every 32 calls.
            core::hint::cold_path();

            self.rng.fill_exact(self.buffer.u8_mut());
            // Needs to be zeroed **after** `self.buffer` is filled (see below).
            self.index = 0;
        }

        // This bounds check gets optimized out when `self.index`
        // is the last thing touched in the above branch.
        let ret = self.buffer.u64_get(self.index);
        // Must be **after** `u64_get` or we fuck everything up.
        self.index += 1;

        ret
    }
}
