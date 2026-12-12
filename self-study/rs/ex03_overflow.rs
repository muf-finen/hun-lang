// Ex03 Rust: i32 overflow ใน debug -> panic ทันที
fn main() {
    let mut cmd: i32 = i32::MAX;
    cmd += 1;
    println!("{}", cmd);
}
