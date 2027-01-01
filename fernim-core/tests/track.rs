use fernim_core::anim::Eval;
use fernim_core::prelude::*;
use fernim_core::timeline::{EvalError, Frame, Timeline};

#[test]
fn timeline_is_send_sync() {
    fn f<T: Send + Sync>() {}
    f::<Timeline>();
    f::<Handle<VItem>>();
    f::<Frame>();
}

#[test]
fn eval_blanket_impl_for_closures() {
    let e: Box<dyn Eval<ValueTracker>> = Box::new(|a: f32| ValueTracker::new(a * 2.0));
    assert_eq!(e.eval(0.5).value(), 1.0);
}

#[test]
fn eval_error_display() {
    assert!(!EvalError::InvalidTime.to_string().is_empty());
    let e = EvalError::Cycle {
        items: vec!["a".into(), "b".into()],
    };
    let s = e.to_string();
    assert!(s.contains('a') && s.contains('b'), "{s}");
    let _: &dyn std::error::Error = &e;
}
