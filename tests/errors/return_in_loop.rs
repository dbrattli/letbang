use letbang::option;

fn main() {
    let _ = option! {
        for! a in [1, 2] {
            if a > 1 {
                return a;
            }
        }
        return 0;
    };
}
