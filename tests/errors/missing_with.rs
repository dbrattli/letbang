use letbang::option;

fn main() {
    let _ = option! {
        try! {
            return 1;
        } catch _error => {
            return 2;
        }
    };
}
