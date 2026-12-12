fn main(){ let x:i32=i32::MAX; match x.checked_add(1){ Some(v)=>println!("{}",v), None=>println!("TRAP") } }
