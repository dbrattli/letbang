use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;

use futures::executor::block_on;
use letbang::{builder, SendAsyncResult, SendAsyncResultBuilder};

fn half<'a>(x: i32) -> SendAsyncResult<'a, i32, String> {
    Box::pin(async move {
        if x % 2 == 0 {
            Ok(x / 2)
        } else {
            Err(format!("{x} is odd"))
        }
    })
}

fn add<'a>(total: &'a AtomicU32, amount: u32) -> SendAsyncResult<'a, (), String> {
    Box::pin(async move {
        total.fetch_add(amount, Ordering::Relaxed);
        Ok(())
    })
}

#[test]
fn an_owned_computation_runs_on_another_thread() {
    let label = String::from("sum");
    let computation = builder! {
        SendAsyncResultBuilder::<String>::new();
        let! a = half(8);
        and! b = half(6);
        let! c = half(a);
        return format!("{label}: {}", a + b + c);
    };

    let value = thread::spawn(move || block_on(computation)).join().unwrap();
    assert_eq!(value, Ok("sum: 9".to_owned()));
}

#[test]
fn a_borrowing_computation_runs_on_a_scoped_thread() {
    let total = AtomicU32::new(0);
    let total = &total;
    let computation = builder! {
        SendAsyncResultBuilder::<String>::new();
        for! amount in vec![1, 2, 3] {
            do! add(total, amount);
        }
        while! total.load(Ordering::Relaxed) < 10 {
            do! add(total, 1);
        }
        return total.load(Ordering::Relaxed);
    };

    let value = thread::scope(|scope| scope.spawn(|| block_on(computation)).join().unwrap());
    assert_eq!(value, Ok(10));
}

#[test]
fn a_try_handler_recovers_on_another_thread() {
    let computation = builder! {
        SendAsyncResultBuilder::<String>::new();
        try! {
            let! a = half(8);
            and! b = half(3);
            return format!("{}", a + b);
        } with error => {
            return error;
        }
    };

    let value = thread::spawn(move || block_on(computation)).join().unwrap();
    assert_eq!(value, Ok("3 is odd".to_owned()));
}
