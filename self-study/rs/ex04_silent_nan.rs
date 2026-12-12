// Ex04 Rust: NaN เงียบเหมือนกัน
fn main() {
    let x = f64::NAN;
    println!("{} {}", x > 1.0, x <= 1.0);
}
