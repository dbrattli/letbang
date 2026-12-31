use letbang::{builder, OptionBuilder};

fn main() {
    let _ = builder! {
        OptionBuilder;
        if true {
            if false {
                return 1;
            }
        }
        return 2;
    };
}
