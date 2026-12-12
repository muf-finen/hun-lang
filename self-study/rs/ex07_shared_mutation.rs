// Ex07 Rust: think แก้ state ร่วม -> borrow checker กันที่ compile ถ้าแชร์ &mut
fn main() {
    let mut force = 0.0f64;
    let reflex = |force: f64| force * 2.0;
    force = 999.0;
    println!("{}", reflex(force));
}
