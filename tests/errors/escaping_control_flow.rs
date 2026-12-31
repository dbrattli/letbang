#![allow(unused_imports)]

use letbang::{async_result, builder, result, ResultBuilder};

fn main() {
    let _ = result! {
        let! a = Ok::<_, ()>(Some(1)?);
        return a;
    };
    let _ = builder! {
        ResultBuilder::<()>::new();
        let a = if true { return } else { 1 };
        return a;
    };
    let _ = async_result! {
        return std::future::ready(1).await;
    };
    loop {
        let _ = result! {
            do! Ok::<_, ()>(break);
            return 1;
        };
    }
}
