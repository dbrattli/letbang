use letbang::option;

fn main() {
    let _ = option! {
        yield 1;
        return 2;
    };
}
