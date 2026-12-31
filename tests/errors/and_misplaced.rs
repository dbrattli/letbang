use letbang::validation;

fn main() {
    let _ = validation! {
        do! Ok::<_, ()>(1);
        and! a = Ok(2);
        return a;
    };
}
