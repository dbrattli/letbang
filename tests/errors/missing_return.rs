use letbang::option;

fn main() {
    let _ = option! {
        let! a = Some(1);
        if a > 0 {
            return a;
        }
    };
}
