use letbang::option;

fn main() {
    let _ = option! {
        println!("hello");
        return 1;
    };
}
