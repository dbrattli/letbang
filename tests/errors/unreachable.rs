use letbang::option;

fn main() {
    let _ = option! {
        return 1;
        let! a = Some(2);
    };
}
