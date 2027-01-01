//! Compares the performance of various RNG crates when
//! filling a large slice with random values.

use chacha20::ChaCha8Rng;
use rand::{Rng, SeedableRng, rngs::StdRng};
use rayon::prelude::*;
use std::{hint::black_box, time::Instant};
use ya_rand::*;

const ITERATIONS: usize = 1 << 24;

fn main() {
    // Make sure rayon and TLS generators have been initialized.
    let (_, _) = rayon::join(
        || black_box(rand::random::<u64>()),
        || black_box(fastrand::u64(..)),
    );

    let mut v = new_vec();
    let mut rng = StdRng::from_rng(&mut rand::rng());
    let sequential_local_rand = time_in_nanos(move || {
        v.iter_mut().for_each(|v| {
            *v = rng.next_u64();
        });
        black_box(&v);
    });

    let mut v = new_vec();
    let mut rng = fastrand::Rng::with_seed(fastrand::u64(..));
    let sequential_local_fastrand = time_in_nanos(move || {
        v.iter_mut().for_each(|v| {
            *v = rng.u64(..);
        });
        black_box(&v);
    });

    let mut v = new_vec();
    let mut rng = ShiroRng::new();
    let sequential_local_yarand = time_in_nanos(move || {
        v.iter_mut().for_each(|v| {
            *v = rng.u64();
        });
        black_box(&v);
    });

    let mut v = new_vec();
    let mut rng = SecureRng::new();
    let sequential_local_yarand_secure = time_in_nanos(move || {
        v.iter_mut().for_each(|v| {
            *v = rng.u64();
        });
        black_box(&v);
    });

    let mut v = new_vec();
    let mut rng = ChaCha8Rng::from_rng(&mut rand::rng());
    let sequential_local_chacha20 = time_in_nanos(move || {
        v.iter_mut().for_each(|v| {
            *v = rng.next_u64();
        });
        black_box(&v);
    });

    let mut v = new_vec();
    let mut rng = oorandom::Rand64::new(rand::random());
    let sequential_local_oorand = time_in_nanos(move || {
        v.iter_mut().for_each(|v| {
            *v = rng.rand_u64();
        });
        black_box(&v);
    });

    let mut v = new_vec();
    let sequential_tls_rand = time_in_nanos(move || {
        v.iter_mut().for_each(|v| {
            *v = rand::random::<u64>();
        });
        black_box(&v);
    });

    let mut v = new_vec();
    let sequential_tls_fastrand = time_in_nanos(move || {
        v.iter_mut().for_each(|v| {
            *v = fastrand::u64(..);
        });
        black_box(&v);
    });

    let mut v = new_vec();
    let parallel_local_yarand = time_in_nanos(move || {
        v.par_iter_mut().for_each_init(ShiroRng::new, |rng, v| {
            *v = rng.u64();
        });
        black_box(&v);
    });

    let mut v = new_vec();
    let parallel_local_yarand_secure = time_in_nanos(move || {
        v.par_iter_mut().for_each_init(SecureRng::new, |rng, v| {
            *v = rng.u64();
        });
        black_box(&v);
    });

    let mut v = new_vec();
    let parallel_tls_rand = time_in_nanos(move || {
        v.par_iter_mut().for_each(|v| {
            *v = rand::random::<u64>();
        });
        black_box(&v);
    });

    let mut v = new_vec();
    let parallel_tls_fastrand = time_in_nanos(move || {
        v.par_iter_mut().for_each(|v| {
            *v = fastrand::u64(..);
        });
        black_box(&v);
    });

    println!(
        "Filling a slice with {} values || Average nanoseconds per value generated:\n\
         ----------------------------------------------------------------\n\
         Sequential (local) `rand`       (secure) average time: {:>5.2}\n\
         Sequential (local) `fastrand` (unsecure) average time: {:>5.2}\n\
         Sequential (local) `ya-rand`  (unsecure) average time: {:>5.2} <-- You are here\n\
         Sequential (local) `ya-rand`    (secure) average time: {:>5.2} <-- and here\n\
         Sequential (local) `chacha20`   (secure) average time: {:>5.2}\n\
         Sequential (local) `oorandom` (unsecure) average time: {:>5.2}\n\
         \n\
         Sequential (TLS)   `rand`       (secure) average time: {:>5.2} <-- How most people use `rand`\n\
         Sequential (TLS)   `fastrand` (unsecure) average time: {:>5.2}\n\
         \n\
         Parallel   (local) `ya-rand`  (unsecure) average time: {:>5.2} <-- You are here\n\
         Parallel   (local) `ya-rand`    (secure) average time: {:>5.2} <-- and here\n\
         \n\
         Parallel   (TLS)   `rand`       (secure) average time: {:>5.2}\n\
         Parallel   (TLS)   `fastrand` (unsecure) average time: {:>5.2}\n\
         ----------------------------------------------------------------\n",
        ITERATIONS,
        sequential_local_rand,
        sequential_local_fastrand,
        sequential_local_yarand,
        sequential_local_yarand_secure,
        sequential_local_chacha20,
        sequential_local_oorand,
        sequential_tls_rand,
        sequential_tls_fastrand,
        parallel_local_yarand,
        parallel_local_yarand_secure,
        parallel_tls_rand,
        parallel_tls_fastrand
    );
}

/// Using a non-zero initializer is crucial, as it ensures
/// our program page-faults the entire allocation before testing
/// of the actual RNG begins. Without this, measurements are
/// very inconsistent and entirely unreliable.
#[inline]
fn new_vec() -> Vec<u64> {
    vec![u64::MAX; ITERATIONS]
}

#[inline(never)]
fn time_in_nanos<F: FnMut()>(mut op: F) -> f64 {
    let start = Instant::now();
    op();
    let delta = start.elapsed().as_secs_f64();
    delta / (ITERATIONS as f64) * 1e9
}
