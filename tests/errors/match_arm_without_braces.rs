use letbang::option;

fn main() {
    let _ = option! {
        match Some(1) {
            Some(a) => { return a; }
            None => return 0,
        }
    };
}
