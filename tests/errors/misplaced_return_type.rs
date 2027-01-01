use letbang::{option, result};

fn main() {
    let _ = option! {
        -> Option<_>;
        return 1;
    };
    let _ = result! {
        let! a = Ok::<_, ()>(1);
        -> Result<_, ()>;
        return a;
    };
}
