fn main(){ let f: Option<f64>=None; match f { Some(v)=>println!("{}", v+1.0), None=>println!("MISSING") } }
