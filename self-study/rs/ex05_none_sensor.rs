// Ex05 Rust: sensor หายเป็น Option ต้อง unwrap ไม่งั้นไม่ compile
fn read_force() -> Option<f64> { None }
fn main() {
    let f = read_force().unwrap();
    println!("{}", f + 1.0);
}
