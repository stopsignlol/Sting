use std::fs;
use std::process;

#[inline]
fn c_add(a: i32, b: i32) -> i32 {
    a.checked_add(b).unwrap_or_else(|| {
        eprintln!("error: arithmetic overflow");
        process::exit(1);
    })
}

#[inline]
fn c_sub(a: i32, b: i32) -> i32 {
    a.checked_sub(b).unwrap_or_else(|| {
        eprintln!("error: arithmetic overflow");
        process::exit(1);
    })
}

#[inline]
fn c_mul(a: i32, b: i32) -> i32 {
    a.checked_mul(b).unwrap_or_else(|| {
        eprintln!("error: arithmetic overflow");
        process::exit(1);
    })
}

#[inline]
fn c_div(a: i32, b: i32) -> i32 {
    if b == 0 {
        eprintln!("error: division by zero");
        process::exit(1);
    }
    a.checked_div(b).unwrap_or_else(|| {
        eprintln!("error: arithmetic overflow");
        process::exit(1);
    })
}

fn rem_checked(a: i32, b: i32) -> i32 {
    c_sub(a, c_mul(c_div(a, b), b))
}

fn is_prime(x: i32) -> i32 {
    if x < 2 {
        return 0;
    }
    let mut d: i32 = 2;
    let mut ok: i32 = 1;
    while c_mul(d, d) <= x {
        if rem_checked(x, d) == 0 {
            ok = 0;
            d = x;
        } else {
            d = c_add(d, 1);
        }
    }
    ok
}

fn count_primes(n: i32) -> i32 {
    let mut x: i32 = 2;
    let mut count: i32 = 0;
    while x <= n {
        if is_prime(x) != 0 {
            count = c_add(count, 1);
        }
        x = c_add(x, 1);
    }
    count
}

fn collatz_steps(start: i32) -> i32 {
    let mut v: i32 = start;
    let mut steps: i32 = 0;
    while v > 1 {
        if rem_checked(v, 2) == 0 {
            v = c_div(v, 2);
        } else {
            v = c_add(c_mul(3, v), 1);
        }
        steps = c_add(steps, 1);
    }
    steps
}

fn collatz_sum(n: i32) -> i32 {
    let mut k: i32 = 1;
    let mut total: i32 = 0;
    while k <= n {
        total = c_add(total, collatz_steps(k));
        k = c_add(k, 1);
    }
    total
}

fn gcd(a0: i32, b0: i32) -> i32 {
    let mut a: i32 = a0;
    let mut b: i32 = b0;
    while b != 0 {
        let t: i32 = rem_checked(a, b);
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
            total = rem_checked(c_add(total, gcd(i, j)), 1_000_000_007);
            j = c_add(j, 1);
        }
        i = c_add(i, 1);
    }
    total
}

fn compute_checksum(n: i32) -> i32 {
    let p = count_primes(n);
    let c = collatz_sum(n);
    let g = gcd_sum(c_div(n, 30));
    let h1 = rem_checked(c_add(c_mul(p, 31), c), 1_000_000_007);
    let h2 = rem_checked(c_add(h1, g), 1_000_000_007);
    rem_checked(h2, 251)
}

fn main() {
    let data = fs::read("input.bin").unwrap_or_default();
    if data.len() < 2 {
        process::exit(255);
    }
    let n = c_add(data[0] as i32, c_mul(data[1] as i32, 256));
    if n < 30 {
        process::exit(255);
    }
    process::exit(compute_checksum(n));
}
