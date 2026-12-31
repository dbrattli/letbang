use letbang::{option, result};

fn main() {
    let _ = result! {
        let! a = Ok::<_, ()>(1);
        and! b = Ok(2);
        return a + b;
    };
    let _ = option! {
        let! a = Some(1);
        and! b = Some(2);
        return a + b;
    };
}
