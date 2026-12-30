use std::fs;
use std::process;

fn rem(a: i32, b: i32) -> i32 {
    a - (a / b) * b
}

fn is_prime(x: i32) -> bool {
    if x < 2 {
        return false;
    }
    let mut d: i32 = 2;
    let mut ok = true;
    while d * d <= x {
        if rem(x, d) == 0 {
            ok = false;
            d = x;
        } else {
            d += 1;
        }
    }
    ok
}

fn count_primes(n: i32) -> i32 {
    let mut x: i32 = 2;
    let mut count: i32 = 0;
    while x <= n {
        if is_prime(x) {
            count += 1;
        }
        x += 1;
    }
    count
}

fn collatz_steps(start: i32) -> i32 {
    let mut v: i32 = start;
    let mut steps: i32 = 0;
    while v > 1 {
        if rem(v, 2) == 0 {
            v /= 2;
        } else {
            v = 3 * v + 1;
        }
        steps += 1;
    }
    steps
}

fn collatz_sum(n: i32) -> i32 {
    let mut k: i32 = 1;
    let mut total: i32 = 0;
    while k <= n {
        total += collatz_steps(k);
        k += 1;
    }
    total
}

fn gcd(mut a: i32, mut b: i32) -> i32 {
    while b != 0 {
        let t = rem(a, b);
        a = b;
        b = t;
    }
    a
}

fn gcd_sum(g: i32) -> i32 {
    let mut i: i32 = 1;
    let mut total: i32 = 0;
    while i <= g {
        let mut j: i32 = 1;
        while j <= g {
            total = rem(total + gcd(i, j), 1_000_000_007);
            j += 1;
        }
        i += 1;
    }
    total
}

fn compute_checksum(n: i32) -> i32 {
    let p = count_primes(n);
    let c = collatz_sum(n);
    let g = gcd_sum(n / 30);
    let h1 = rem(p * 31 + c, 1_000_000_007);
    let h2 = rem(h1 + g, 1_000_000_007);
    rem(h2, 251)
}

fn main() {
    let data = fs::read("input.bin").unwrap_or_default();
    if data.len() < 2 {
        process::exit(255);
    }
    let n = data[0] as i32 + (data[1] as i32) * 256;
    if n < 30 {
        process::exit(255);
    }
    process::exit(compute_checksum(n));
}
