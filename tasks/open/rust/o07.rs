fn main(){ let x=f64::NAN; println!("{}", if !x.is_finite() || x.abs()>3.0 {"REJECT"} else {"OK"}); }
