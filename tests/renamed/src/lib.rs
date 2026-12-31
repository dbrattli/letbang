//! Checks that every macro works when a crate depends on `letbang` by another name.

#[cfg(test)]
mod tests {
    use std::future::ready;

    use futures::executor::block_on;

    fn positive(value: i32) -> Result<i32, String> {
        if value > 0 {
            Ok(value)
        } else {
            Err(format!("{value} is not positive"))
        }
    }

    #[test]
    fn validation_blocks_work() {
        let direct = ce::validation! {
            let! a = positive(0);
            and! b = ce::validate_all([1, -1], positive);
            return (a, b);
        };
        let concurrent = ce::async_validation! {
            let! a = ready(positive(0));
            and! b = ready(positive(-1));
            return (a, b);
        };
        let errors = vec![
            "0 is not positive".to_owned(),
            "-1 is not positive".to_owned(),
        ];

        assert_eq!(direct, Err(errors.clone()));
        assert_eq!(block_on(concurrent), Err(errors));
    }

    #[test]
    fn the_other_blocks_work() {
        let items = ce::seq! { yield 1; yield! [2, 3]; };
        let result = ce::result! { do! positive(1).map(drop); return 1; };
        let option = ce::option! { do! Some(()); return 2; };
        let built = ce::builder! { ce::OptionBuilder; do! Some(()); return 3; };
        let concurrent = ce::async_result! {
            let! a = ready(positive(1));
            and! b = ready(positive(3));
            return a + b;
        };

        assert_eq!(items.collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(result, Ok(1));
        assert_eq!(option, Some(2));
        assert_eq!(built, Some(3));
        assert_eq!(block_on(concurrent), Ok(4));
    }
}
