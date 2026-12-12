use nori_signals::Runtime;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[test]
fn memo_branches_settle_before_views_and_stop_on_unmount() {
    let wakes = Rc::new(Cell::new(0));
    let runtime = Runtime::new({
        let wakes = wakes.clone();
        move || wakes.set(wakes.get() + 1)
    });
    let mut scope = runtime.scope();
    let (source, set) = runtime.create_signal(0);
    let (other, set_other) = runtime.create_signal(0);
    let (which, select) = runtime.create_signal(true);
    let value = runtime.create_memo(move || {
        if which.get() {
            source.get()
        } else {
            other.get()
        }
    });
    let even = runtime.create_memo({
        let value = value.clone();
        move || value.get() % 2 == 0
    });
    let events = Rc::new(RefCell::new(vec![]));
    scope.effect(move || (value.get(), even.get()), {
        let events = events.clone();
        move |&v| events.borrow_mut().push(v)
    });
    let cleaned = Rc::new(Cell::new(false));
    scope.on_cleanup({
        let cleaned = cleaned.clone();
        move || cleaned.set(true)
    });
    set.set(2);
    set.update(|n| n + 1);
    assert_eq!(wakes.get(), 1);
    runtime.flush();
    select.set(false);
    set_other.set(4);
    runtime.flush();
    set.set(5);
    runtime.flush();
    set_other.set(7);
    drop(scope);
    runtime.flush();
    assert!(cleaned.get());
    assert_eq!(*events.borrow(), [(3, false), (4, true)]);
}

#[test]
fn unrelated_changes_do_not_invalidate_a_mounted_section() {
    let runtime = Runtime::new(|| {});
    let (tools, set_tools) = runtime.create_signal((0, 0));
    let selection = runtime.create_memo(move || tools.get().1);
    let dirty = Rc::new(Cell::new(0));
    let view = runtime.create_reaction({
        let dirty = dirty.clone();
        move || dirty.set(dirty.get() + 1)
    });
    view.track(|| selection.get());
    set_tools.set((1, 0));
    runtime.flush();
    assert_eq!(dirty.get(), 0);
    set_tools.set((2, 1));
    runtime.flush();
    set_tools.set((2, 2));
    runtime.flush();
    assert_eq!(dirty.get(), 1);
    assert_eq!(view.track(|| selection.get()), 2);
    set_tools.set((2, 3));
    runtime.flush();
    assert_eq!(dirty.get(), 2);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn asynchronous_loads_settle_on_flush_and_ignore_replaced_or_unmounted_work() {
    use std::{sync::mpsc, time::Duration};
    let runtime = Runtime::new(|| {});
    let (notify, wakes) = mpsc::channel();
    let flush = || {
        wakes.recv_timeout(Duration::from_secs(5)).unwrap();
        runtime.flush();
    };
    let mut data = runtime.resource(
        move || {
            let _ = notify.send(());
        },
        || 1,
    );
    let value = data.read();
    assert_eq!(value.get(), None);
    flush();
    assert_eq!(value.get(), Some(1));
    let (resume, wait) = mpsc::channel();
    data.reload(move || wait.recv().unwrap());
    assert_eq!(value.get(), Some(1));
    data.reload(|| 3);
    let _ = resume.send(2);
    flush();
    assert_eq!(value.get(), Some(3));
    runtime.flush();
    assert_eq!(value.get(), Some(3));
    data.reload(|| 4);
    drop(data);
    runtime.flush();
    assert_eq!(value.get(), Some(3));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn task_moves_results_once_after_the_ui_flush() {
    use std::{sync::mpsc, time::Duration};
    struct Document(String);
    let runtime = Runtime::new(|| {});
    let (wake, receiver) = mpsc::channel();
    let task = runtime.task(
        move || wake.send(()).unwrap(),
        || Document("revision".into()),
    );
    receiver.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(task.try_take().is_none());
    runtime.flush();
    assert_eq!(task.try_take().unwrap().0, "revision");
    assert!(task.try_take().is_none());
}
