// Ex08 Rust: index เกินช่วง -> panic ตอนรัน (ถ้า index เป็นค่าคงที่ compiler จับได้บางเคส)
fn main() {
    let joints = [0.1f64, 0.2, 0.3];
    println!("{}", joints[5]);
}
