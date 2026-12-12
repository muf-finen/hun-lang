fn main(){ let x=0.05f64; println!("{}", if !(0.0..=0.08).contains(&x) {"REJECT"} else {"OK"}); }
