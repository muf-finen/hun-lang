// Ex06 Rust: loop ช้าเกิน deadline (2ms) โปรแกรมไม่รู้เอง ต้องวัดเอง
use std::time::Instant;
fn main() {
    let start = Instant::now();
    let mut total: i64 = 0;
    for i in 0..200000 { total += i; }
    println!("elapsed={:?} total={}", start.elapsed(), total);
}
