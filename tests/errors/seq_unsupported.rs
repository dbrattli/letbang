use letbang::seq;

fn main() {
    let _ = seq! {
        let! a = Some(1);
        yield 1;
    };
    let _ = seq! {
        do! Some(());
        yield 1;
    };
    let _ = seq! {
        match! Some(1) {
            _ => { yield 1; }
        }
    };
    let _ = seq! {
        yield 1;
        return 2;
    };
}
